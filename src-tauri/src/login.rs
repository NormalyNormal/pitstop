//! Logowanie do Pitstopa przez Steam (OpenID 2.0, „Sign in through Steam”).
//!
//! 1. Pitstop otwiera lokalny port 127.0.0.1:<losowy> i stronę logowania Steama w przeglądarce.
//! 2. Po zalogowaniu Steam przekierowuje przeglądarkę na http://127.0.0.1:<port>/callback?...
//! 3. Pitstop sprawdza podpis odpowiedzi bezpośrednio na serwerze Steama (check_authentication)
//!    i dopiero wtedy przyjmuje SteamID. Hasło nigdy nie trafia do Pitstopa.

use crate::account::url_encode;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

const OPENID: &str = "https://steamcommunity.com/openid/login";
const ID_PREFIX: &str = "https://steamcommunity.com/openid/id/";
const TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PitstopAccount {
    pub steamid: String,
    pub name: String,
    #[serde(default)]
    pub avatar: String,
    #[serde(default)]
    pub signed_in_at: u64,
}

fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                match hex {
                    Some(v) => {
                        out.push(v);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_query(q: &str) -> Vec<(String, String)> {
    q.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (url_decode(k), url_decode(v))
        })
        .collect()
}

fn respond(stream: &mut TcpStream, status: &str, body: &str) {
    let html = format!(
        "<!doctype html><meta charset=utf-8><title>Pitstop</title>\
         <body style=\"font-family:-apple-system,Segoe UI,sans-serif;background:#0e1013;color:#e8eaed;\
         display:grid;place-items:center;height:100vh;margin:0\"><div style=\"text-align:center\">{body}</div>"
    );
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
        html.len()
    );
    let _ = stream.write_all(resp.as_bytes());
}

/// Czeka na przekierowanie ze Steama i zwraca parametry OpenID.
fn wait_for_callback(listener: &TcpListener) -> Result<Vec<(String, String)>, String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let start = Instant::now();
    loop {
        if start.elapsed() > TIMEOUT {
            return Err(tr!("Minął czas na zalogowanie. Spróbuj ponownie.", "Sign-in timed out. Please try again."));
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut buf = vec![0u8; 16 * 1024];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let target = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("");
                let Some(query) = target.strip_prefix("/callback?") else {
                    respond(&mut stream, "404 Not Found", "");
                    continue;
                };
                let params = parse_query(query);
                let ok = params.iter().any(|(k, v)| k == "openid.mode" && v == "id_res");
                respond(
                    &mut stream,
                    "200 OK",
                    &if ok {
                        tr!(
                            "<h2>Zalogowano ✓</h2><p>Możesz zamknąć tę kartę i wrócić do Pitstopa.</p>",
                            "<h2>Signed in ✓</h2><p>You can close this tab and return to Pitstop.</p>"
                        )
                    } else {
                        tr!("<h2>Logowanie anulowane</h2>", "<h2>Sign-in cancelled</h2>")
                    },
                );
                if !ok {
                    return Err(tr!("Logowanie zostało anulowane.", "Sign-in was cancelled."));
                }
                return Ok(params);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(150)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// Sprawdza odpowiedź u Steama i zwraca SteamID64.
fn verify(params: &[(String, String)], return_to: &str) -> Result<String, String> {
    let get = |k: &str| params.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str());
    if get("openid.return_to") != Some(return_to) {
        return Err(tr!("Nieprawidłowa odpowiedź logowania.", "Invalid sign-in response."));
    }
    let claimed = get("openid.claimed_id").unwrap_or("");
    let steamid = claimed.strip_prefix(ID_PREFIX).unwrap_or("").to_string();
    if steamid.len() != 17 || !steamid.chars().all(|c| c.is_ascii_digit()) {
        return Err(tr!("Steam nie zwrócił poprawnego SteamID.", "Steam did not return a valid SteamID."));
    }
    let form: Vec<(&str, &str)> = params
        .iter()
        .map(|(k, v)| if k == "openid.mode" { (k.as_str(), "check_authentication") } else { (k.as_str(), v.as_str()) })
        .collect();
    let body = ureq::post(OPENID)
        .timeout(Duration::from_secs(20))
        .send_form(&form)
        .map_err(|e| tr!("Nie udało się potwierdzić logowania u Steama: {e}", "Could not verify sign-in with Steam: {e}"))?
        .into_string()
        .map_err(|e| e.to_string())?;
    if body.lines().any(|l| l.trim() == "is_valid:true") {
        Ok(steamid)
    } else {
        Err(tr!("Steam nie potwierdził logowania.", "Steam did not confirm the sign-in."))
    }
}

fn xml_field(xml: &str, tag: &str) -> Option<String> {
    let start = xml.find(&format!("<{tag}>"))? + tag.len() + 2;
    let end = start + xml[start..].find(&format!("</{tag}>"))?;
    let raw = xml[start..end].trim();
    let raw = raw.strip_prefix("<![CDATA[").and_then(|r| r.strip_suffix("]]>")).unwrap_or(raw);
    Some(raw.trim().to_string())
}

/// Nazwa i awatar z publicznego profilu (bez klucza API).
fn profile(steamid: &str) -> (String, String) {
    let url = format!("https://steamcommunity.com/profiles/{steamid}/?xml=1");
    let xml = ureq::get(&url)
        .timeout(Duration::from_secs(15))
        .call()
        .ok()
        .and_then(|r| r.into_string().ok())
        .unwrap_or_default();
    (
        xml_field(&xml, "steamID").filter(|s| !s.is_empty()).unwrap_or_else(|| steamid.to_string()),
        xml_field(&xml, "avatarFull").unwrap_or_default(),
    )
}

/// Pełne logowanie. `open` otwiera adres w przeglądarce.
pub fn sign_in(open: impl Fn(&str) -> Result<(), String>) -> Result<PitstopAccount, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let realm = format!("http://127.0.0.1:{port}");
    let return_to = format!("{realm}/callback");
    let select = "http://specs.openid.net/auth/2.0/identifier_select";
    let url = format!(
        "{OPENID}?openid.ns={}&openid.mode=checkid_setup&openid.return_to={}&openid.realm={}&openid.identity={}&openid.claimed_id={}",
        url_encode("http://specs.openid.net/auth/2.0"),
        url_encode(&return_to),
        url_encode(&realm),
        url_encode(select),
        url_encode(select),
    );
    open(&url)?;
    let params = wait_for_callback(&listener)?;
    let steamid = verify(&params, &return_to)?;
    let (name, avatar) = profile(&steamid);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Ok(PitstopAccount { steamid, name, avatar, signed_in_at: now })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_query() {
        let q = parse_query("openid.mode=id_res&openid.claimed_id=https%3A%2F%2Fsteamcommunity.com%2Fopenid%2Fid%2F76561198000000000&x=a+b");
        assert_eq!(q[0], ("openid.mode".into(), "id_res".into()));
        assert_eq!(q[1].1, "https://steamcommunity.com/openid/id/76561198000000000");
        assert_eq!(q[2].1, "a b");
    }

    #[test]
    fn reads_xml_cdata() {
        let xml = "<profile><steamID><![CDATA[Nikt]]></steamID><avatarFull><![CDATA[https://a/b.jpg]]></avatarFull></profile>";
        assert_eq!(xml_field(xml, "steamID").as_deref(), Some("Nikt"));
        assert_eq!(xml_field(xml, "avatarFull").as_deref(), Some("https://a/b.jpg"));
    }
}
