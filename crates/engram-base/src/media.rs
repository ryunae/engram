//! 노트 본문이 가리키는 그림(`/img/번호`)과 붙인 파일(`/file/번호`)을 브라우저에 줄 때의 규칙. 옛 화면과 새 화면이 같은 것을 쓴다.
//! API 는 바이트를 16진 글자(`hex`)로 준다. 화면은 그것을 바이트로 바꿔 아래 종류와 머리글로만 낸다.
//! - 그림은 넷뿐이다(스크립트를 담는 SVG 없음). 다른 사이트의 페이지가 끌어다 쓰지 못하게 한다(화면이 CORP same-origin 을 붙인다).
//! - 파일은 늘 내려받기(attachment)다. 페이지·스크립트가 될 수 있는 종류는 이름표도 붙이지 않고, 모든 하위 요청을 막는 CSP 에 sandbox 를 건다.

/// 받는 그림 종류. API(`writes::image_add`)와 마이그레이션 052 와 같다.
pub const IMAGE_MIMES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

/// 내려받을 때 브라우저에 그 종류로 알리는 것. 나머지는 `application/octet-stream` 이다.
/// 모두 내려받기(attachment)로만 주지만, 페이지·스크립트가 될 수 있는 종류(html·svg·xml·js)는 이름표도 붙이지 않는다.
pub const FILE_SHOWN: [&str; 16] = [
    "application/pdf",
    "application/zip",
    "application/msword",
    "application/vnd.ms-excel",
    "application/vnd.ms-powerpoint",
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    "application/x-hwp",
    "application/haansofthwpx",
    "text/plain",
    "text/csv",
    "image/png",
    "image/jpeg",
    "audio/mpeg",
    "video/mp4",
];

/// 그림 답의 CSP. 그림 하나뿐이라 아무것도 싣지 않는다.
pub const IMAGE_CSP: &str = "default-src 'none'";
/// 파일 답의 CSP. 페이지로 열려도 스크립트·하위 요청이 돌지 않는다.
pub const FILE_CSP: &str = "default-src 'none'; sandbox";
/// 번호의 바이트와 이름은 바뀌지 않아 브라우저가 오래 들고 있어도 된다(이 기기에만).
pub const IMMUTABLE: &str = "private, max-age=31536000, immutable";

/// 번호 주소의 번호(`/img/12`, `/file/3`): 숫자 1~18자.
pub fn id_ok(id: &str) -> bool {
    (1..=18).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

/// 파일을 내려받을 때 알릴 종류. [`FILE_SHOWN`] 밖이면 `application/octet-stream` 이다.
pub fn file_type(mime: &str) -> &str {
    if FILE_SHOWN.contains(&mime) { mime } else { "application/octet-stream" }
}

/// `attachment; filename="…"; filename*=UTF-8''…`. 앞쪽은 ASCII 만 남긴 대체 이름이고(따옴표·역빗금·제어 글자는 `_`),
/// 뒤쪽이 진짜 이름(RFC 6266·5987)이다. 머리글에 줄바꿈이 들어갈 수 없게 둘 다 글자를 고른다.
pub fn disposition(name: &str) -> String {
    let plain: String = name.chars().map(|c| if c.is_ascii_graphic() && c != '"' && c != '\\' || c == ' ' { c } else { '_' }).collect();
    let mut enc = String::new();
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&b) {
            enc.push(char::from(b));
        } else {
            enc.push_str(&format!("%{b:02X}"));
        }
    }
    format!("attachment; filename=\"{plain}\"; filename*=UTF-8''{enc}")
}

/// 소문자 16진 글자 -> 바이트. 다른 글자가 있거나 홀수 길이면 `None`.
pub fn unhex(hex: &str) -> Option<Vec<u8>> {
    let digit = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    };
    let b = hex.as_bytes();
    if b.len() % 2 == 1 {
        return None;
    }
    b.chunks(2).map(|p| Some(digit(p[0])? << 4 | digit(p[1])?)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_bytes() {
        assert_eq!(
            disposition("보고서 (최종).pdf"),
            "attachment; filename=\"___ (__).pdf\"; filename*=UTF-8''%EB%B3%B4%EA%B3%A0%EC%84%9C%20%28%EC%B5%9C%EC%A2%85%29.pdf"
        );
        assert_eq!(disposition("a\"b\\c\r\n.txt"), "attachment; filename=\"a_b_c__.txt\"; filename*=UTF-8''a%22b%5Cc%0D%0A.txt");
        assert_eq!(unhex("00ff7a"), Some(vec![0, 255, 0x7a]));
        assert_eq!(unhex("0"), None);
        assert_eq!(unhex("FF"), None, "대문자는 API 가 주지 않는다");
        assert_eq!(file_type("application/pdf"), "application/pdf");
        for odd in ["text/html", "image/svg+xml", "application/xml", "text/javascript", ""] {
            assert_eq!(file_type(odd), "application/octet-stream", "{odd}");
        }
        assert!(id_ok("12") && id_ok("123456789012345678"));
        for bad in ["", "1x", "../1", "1234567890123456789", "-1"] {
            assert!(!id_ok(bad), "{bad}");
        }
    }
}
