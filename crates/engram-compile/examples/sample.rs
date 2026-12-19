//! 견본 파일을 형식마다 하나씩 폴더에 쓴다: `cargo run -p engram-compile --example sample -- <폴더>`. 워드·한글·PDF·전자책 보기에서 눈으로 볼 때 쓴다.

use engram_compile::{Book, Format, Part, compile};

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| ".".to_owned());
    let long = "그날 밤, 달은 유난히 낮게 떠 있었다. 서연은 창가에 서서 \"정말 가야 해?\" 하고 물었지만, 대답은 돌아오지 않았다. \
                바람이 커튼을 밀어 올렸다가 놓았다. The quick brown fox jumps over the lazy dog, 그리고 숫자 1,234,567 도 지나간다. "
        .repeat(6);
    let scene = |body: &str| Part { heading: None, depth: 2, body: body.to_owned() };
    let book = Book {
        title: "달의 뒷면".to_owned(),
        parts: vec![
            Part {
                heading: Some("1화 낮은 달".to_owned()),
                depth: 1,
                body: format!(
                    "{long}\n\n그는 **크게** 웃었다[^1]. *속으로는* 울고 있었다[^속].\n\n[^1]: 웃음소리는 옆방까지 들렸다.\n[^속]: 아무도 *몰랐다*.\n\n---\n\n「돌아올게.」\n{long}"
                ),
            },
            Part { heading: Some("2화 빈 방".to_owned()), depth: 1, body: String::new() },
            scene(&format!("# 아침\n{long}")),
            scene(&long.repeat(8)),
        ],
    };
    for f in Format::ALL {
        let path = format!("{dir}/sample.{}", f.ext());
        std::fs::write(&path, compile(&book, f).expect("compile")).expect("write");
        println!("{path}");
    }
}
