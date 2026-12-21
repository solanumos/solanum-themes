use solanum_common::theme::{Colour, Theme};
use solanum_common::words::t;

pub const KEYS: [&str; 23] = [
    "bg", "fg", "fg-2", "raise", "line", "dim", "accent", "color0", "color1", "color2", "color3",
    "color4", "color5", "color6", "color7", "color8", "color9", "color10", "color11", "color12",
    "color13", "color14", "color15",
];

fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            other if u32::from(other) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", u32::from(other)))
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn target(key: &str) -> Option<f64> {
    match key {
        "fg" | "fg-2" => Some(4.5),
        "accent" => Some(3.0),
        _ => None,
    }
}

pub fn json(name: &str, theme: &Theme) -> String {
    let mut swatches = Vec::new();
    let mut fixes = Vec::new();
    for key in KEYS {
        let colour = theme.colour(key);
        let against = if matches!(key, "bg" | "raise" | "line" | "dim") {
            "fg"
        } else {
            "bg"
        };
        let other = theme.colour(against);
        let contrast = (colour.contrast(other) * 10.0).round() / 10.0;
        let mut swatch = format!(
            "{{\"key\":{},\"value\":{},\"contrast\":{contrast:.1},\"against\":{}",
            quote(key),
            quote(&colour.to_string()),
            quote(against)
        );
        if let Some(target) = target(key) {
            swatch.push_str(&format!(",\"target\":{target:.1}"));
            if colour.contrast(other) < target {
                let fixed: Colour = colour.readable(other, target);
                let text = t(
                    "%s is %s:1 on %s; %s would be %s:1",
                    &[
                        &key,
                        &format!("{contrast:.1}"),
                        &against,
                        &fixed,
                        &format!("{:.1}", fixed.contrast(other)),
                    ],
                );
                fixes.push(quote(&text));
            }
        }
        swatch.push('}');
        swatches.push(swatch);
    }
    format!(
        "{{\"name\":{},\"mode\":{},\"colours\":[{}],\"fixes\":[{}]}}\n",
        quote(name),
        quote(theme.value("mode").unwrap_or("")),
        swatches.join(","),
        fixes.join(",")
    )
}
