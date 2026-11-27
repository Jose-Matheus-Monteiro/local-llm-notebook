use crate::platform::process::run;
use anyhow::{Context, Result, bail, ensure};
use std::io::Read;
use std::net::{IpAddr, ToSocketAddrs};
use std::process::Command;
use std::time::{Duration, Instant};
use url::{Host, Url};

const MAX_BODY: u64 = 8 * 1024 * 1024;
const MAX_HEADERS: usize = 64 * 1024;
const MAX_REDIRECTS: usize = 5;

pub(super) struct Page {
    pub(super) url: Url,
    pub(super) content_type: String,
    pub(super) bytes: Vec<u8>,
}

pub(crate) fn parse(value: &str) -> Result<Url> {
    ensure!(
        value.len() <= 8192 && !value.chars().any(char::is_control),
        "Link inválido"
    );
    let mut url = Url::parse(value).context("Link inválido")?;
    ensure!(
        matches!(url.scheme(), "http" | "https") && url.has_host(),
        "Use um link HTTP ou HTTPS"
    );
    ensure!(
        url.username().is_empty() && url.password().is_none(),
        "Use um link público sem credenciais"
    );
    url.set_fragment(None);
    Ok(url)
}

pub(super) fn download(mut url: Url) -> Result<Page> {
    let deadline = Instant::now() + Duration::from_secs(35);
    for redirect in 0..=MAX_REDIRECTS {
        crate::platform::cancellation::check()?;
        let address = pinned_address(&url)?;
        let time = deadline.saturating_duration_since(Instant::now());
        ensure!(time.as_millis() > 0, "Tempo limite ao baixar o link");
        let mut command = Command::new("curl");
        command
            .args([
                "-q",
                "--silent",
                "--show-error",
                "--include",
                "--globoff",
                "--noproxy",
                "*",
                "--proto",
                "=http,https",
                "--compressed",
                "--connect-timeout",
                "8",
                "--max-filesize",
            ])
            .arg(MAX_BODY.to_string())
            .arg("--max-time")
            .arg(format!("{:.3}", time.as_secs_f64()));
        if let Some(address) = address {
            command.arg("--resolve").arg(address);
        }
        command.arg("--").arg(url.as_str());
        let mut response = run(
            &mut command,
            time + Duration::from_secs(1),
            MAX_BODY + MAX_HEADERS as u64,
        )?;
        let mut raw = Vec::new();
        (&mut response)
            .take(MAX_BODY + MAX_HEADERS as u64 + 1)
            .read_to_end(&mut raw)?;
        ensure!(
            raw.len() as u64 <= MAX_BODY + MAX_HEADERS as u64,
            "O conteúdo do link excede 8 MiB"
        );
        let (headers, start) = read_headers(&raw)?;
        if matches!(headers.status, 301 | 302 | 303 | 307 | 308) {
            ensure!(
                redirect < MAX_REDIRECTS,
                "O link excedeu o limite de redirecionamentos"
            );
            let location = headers.location.context("Redirecionamento sem destino")?;
            let target = url
                .join(&location)
                .context("Destino de redirecionamento inválido")?;
            url = parse(target.as_str())?;
            continue;
        }
        ensure!(
            (200..300).contains(&headers.status),
            "O site respondeu HTTP {}",
            headers.status
        );
        let bytes = raw.split_off(start);
        ensure!(
            bytes.len() as u64 <= MAX_BODY,
            "O conteúdo do link excede 8 MiB"
        );
        return Ok(Page {
            url,
            content_type: headers.content_type,
            bytes,
        });
    }
    bail!("O link excedeu o limite de redirecionamentos")
}

fn pinned_address(url: &Url) -> Result<Option<String>> {
    match url.host().context("Link sem endereço")? {
        Host::Ipv4(ip) => {
            ensure!(
                public_ip(ip.into()),
                "O link precisa apontar para um endereço público"
            );
            Ok(None)
        }
        Host::Ipv6(ip) => {
            ensure!(
                public_ip(ip.into()),
                "O link precisa apontar para um endereço público"
            );
            Ok(None)
        }
        Host::Domain(host) => {
            ensure!(
                host.bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_')),
                "Nome do servidor inválido"
            );
            let port = url.port_or_known_default().context("Porta desconhecida")?;
            let mut addresses = Vec::new();
            for address in (host, port)
                .to_socket_addrs()
                .context("Falha ao resolver o endereço do site")?
            {
                let ip = address.ip();
                ensure!(
                    public_ip(ip),
                    "O link precisa apontar para um endereço público"
                );
                if !addresses.contains(&ip) {
                    addresses.push(ip);
                }
            }
            ensure!(!addresses.is_empty(), "O site não tem endereço público");
            let hosts = addresses
                .iter()
                .take(16)
                .map(|ip| match ip {
                    IpAddr::V4(ip) => ip.to_string(),
                    IpAddr::V6(ip) => format!("[{ip}]"),
                })
                .collect::<Vec<_>>()
                .join(",");
            // Use the validated addresses for this request, including after each redirect.
            Ok(Some(format!("{host}:{port}:{hosts}")))
        }
    }
}

fn public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => !matches!(
            ip.octets(),
            [0 | 10 | 127 | 224..=255, ..]
                | [100, 64..=127, ..]
                | [169, 254, ..]
                | [172, 16..=31, ..]
                | [192, 0, 0 | 2, _]
                | [192, 88, 99, _]
                | [192, 168, ..]
                | [198, 18 | 19, ..]
                | [198, 51, 100, _]
                | [203, 0, 113, _]
        ),
        IpAddr::V6(ip) => {
            let [first, second, ..] = ip.segments();
            (0x2000..=0x3fff).contains(&first)
                && !matches!(
                    (first, second),
                    (0x2001, 0..=0x1ff | 0xdb8) | (0x2002, _) | (0x3fff, 0..=0xfff)
                )
        }
    }
}

#[derive(Default)]
struct Headers {
    status: u16,
    content_type: String,
    location: Option<String>,
}

fn read_headers(raw: &[u8]) -> Result<(Headers, usize)> {
    let mut offset = 0;
    loop {
        let remaining = raw.get(offset..).context("Resposta HTTP incompleta")?;
        let end = remaining[..remaining.len().min(MAX_HEADERS.saturating_sub(offset))]
            .windows(4)
            .position(|part| part == b"\r\n\r\n")
            .context("Cabeçalho HTTP incompleto ou grande demais")?;
        let headers = String::from_utf8_lossy(&remaining[..end]);
        let mut lines = headers.lines();
        let status = lines
            .next()
            .and_then(|line| line.strip_prefix("HTTP/"))
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|status| status.parse().ok())
            .context("Resposta HTTP inválida")?;
        offset += end + 4;
        if (100..200).contains(&status) {
            continue;
        }
        let mut headers = Headers {
            status,
            ..Headers::default()
        };
        for (name, value) in lines.filter_map(|line| line.split_once(':')) {
            if name.eq_ignore_ascii_case("content-type") {
                headers.content_type = value.trim().to_owned();
            } else if name.eq_ignore_ascii_case("location") {
                headers.location = Some(value.trim().to_owned());
            }
        }
        return Ok((headers, offset));
    }
}

#[cfg(test)]
mod tests {
    use super::{parse, pinned_address, read_headers};

    #[test]
    fn normalizes_links_and_rejects_credentials_or_nonpublic_destinations() {
        assert_eq!(
            parse("HTTPS://example.org/docs#chapter").unwrap().as_str(),
            "https://example.org/docs"
        );
        assert!(parse("file:///not-a-link").is_err());
        assert!(parse("https://user:secret@example.org").is_err());
        for link in [
            "http://127.0.0.1",
            "http://[::1]",
            "http://169.254.169.254",
            "http://10.0.0.1",
            "http://[::ffff:127.0.0.1]",
        ] {
            assert!(pinned_address(&parse(link).unwrap()).is_err(), "{link}");
        }
    }

    #[test]
    fn parses_redirect_after_interim_response() {
        let raw = b"HTTP/1.1 103 Early Hints\r\nLink: </style.css>\r\n\r\nHTTP/2 302\r\nlocation: /page\r\n\r\nbody";
        let (headers, offset) = read_headers(raw).unwrap();
        assert_eq!(headers.status, 302);
        assert_eq!(headers.location.as_deref(), Some("/page"));
        assert_eq!(&raw[offset..], b"body");
    }
}
