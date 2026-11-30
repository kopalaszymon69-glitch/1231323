//! Zestawy znaków do zamiany obrazu na ASCII.
//! Kolejność znaków nie ma znaczenia – program sam mierzy, ile "atramentu"
//! ma każdy znak w wybranej czcionce i układa je od najjaśniejszego.

pub struct Charset {
    pub id: &'static str,
    pub name: &'static str,
    pub chars: &'static str,
}

pub const CHARSETS: &[Charset] = &[
    Charset { id: "standard", name: "Standardowy  ( .:-=+*#%@)", chars: " .:-=+*#%@" },
    Charset {
        id: "detailed",
        name: "Szczegółowy (70 znaków)",
        chars: " .'`^\",:;Il!i><~+_-?][}{1)(|\\/tfjrxnuvczXYUJCLQ0OZmwqpdbkhao*#MW&8%B@$",
    },
    Charset { id: "blocks", name: "Bloki  ( ░▒▓█)", chars: " ░▒▓█" },
    Charset { id: "simple", name: "Prosty  ( .oO@)", chars: " .oO@" },
    Charset { id: "dots", name: "Kropki  ( ·•●)", chars: " ·:•●" },
    Charset { id: "binary", name: "Binarny  (01)", chars: " .01" },
    Charset { id: "lines", name: "Kreski  ( -=≡#)", chars: " -=≡#" },
    Charset { id: "letters", name: "Litery", chars: " ilcoaeszxwmBWM" },
];

pub const CUSTOM_ID: &str = "custom";

/// Zwraca listę znaków dla danego id (albo własny zestaw użytkownika).
pub fn chars_for(id: &str, custom: &str) -> Vec<char> {
    let src = if id == CUSTOM_ID {
        custom
    } else {
        CHARSETS.iter().find(|c| c.id == id).map(|c| c.chars).unwrap_or(CHARSETS[0].chars)
    };
    let mut v: Vec<char> = Vec::new();
    for c in src.chars() {
        if !c.is_control() && !v.contains(&c) {
            v.push(c);
        }
    }
    if !v.contains(&' ') {
        v.insert(0, ' ');
    }
    if v.len() < 2 {
        return chars_for("standard", "");
    }
    v
}
