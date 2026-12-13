use solanum_common::sway::{Output, Sway};

#[derive(Clone, Debug)]
pub struct Screen {
    pub name: String,
    pub about: String,
    pub width: usize,
    pub height: usize,
    pub on: bool,
    pub workspace: Option<String>,
}

pub const FALLBACK: (usize, usize) = (1920, 1080);

fn screen(output: &Output) -> Option<Screen> {
    if !output.active {
        return None;
    }
    let scale = output.scale.filter(|scale| *scale > 0.0).unwrap_or(1.0);
    let (wide, high) = match &output.current_mode {
        Some(mode) => (i64::from(mode.width), i64::from(mode.height)),
        None => (
            (output.rect.width as f64 * scale).round() as i64,
            (output.rect.height as f64 * scale).round() as i64,
        ),
    };
    let turned = matches!(
        output.transform.as_deref(),
        Some("90" | "270" | "flipped-90" | "flipped-270")
    );
    let (wide, high) = if turned { (high, wide) } else { (wide, high) };
    let about = format!("{} {}", output.make, output.model)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    Some(Screen {
        name: output.name.clone(),
        about,
        width: wide.max(1) as usize,
        height: high.max(1) as usize,
        on: output.dpms,
        workspace: output.current_workspace.clone(),
    })
}

pub fn connected() -> Vec<Screen> {
    let Ok(mut sway) = Sway::connect() else {
        return Vec::new();
    };
    sway.outputs()
        .map(|outputs| outputs.iter().filter_map(screen).collect())
        .unwrap_or_default()
}

pub fn largest(screens: &[Screen]) -> (usize, usize) {
    screens
        .iter()
        .map(|screen| (screen.width, screen.height))
        .max_by_key(|(width, height)| width * height)
        .unwrap_or(FALLBACK)
}
