use solanum_common::config::Conf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    Theme,
    Mine,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Battery {
    Rest,
    Slow,
    Play,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renderer {
    Auto,
    Gl,
    Cairo,
}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub whose: Whose,
    pub shuffle: bool,
    pub change: u64,
    pub fit: &'static str,
    pub battery: Battery,
    pub renderer: Renderer,
    pub keep: bool,
}

impl Settings {
    pub fn load() -> Settings {
        let conf = Conf::load("wallpaper", "wallpaper.conf");
        let whose = match conf.word("pictures", &["theme", "mine", "both"]).as_deref() {
            Some("mine") => Whose::Mine,
            Some("both") => Whose::Both,
            _ => Whose::Theme,
        };
        let fits = ["fill", "fit", "stretch", "centre", "tile"];
        let fit = match conf.word("fit", &fits).as_deref() {
            Some("fit") => "fit",
            Some("stretch") => "stretch",
            Some("centre") => "center",
            Some("tile") => "tile",
            _ => "fill",
        };
        let battery = match conf.word("battery", &["rest", "slow", "play"]).as_deref() {
            Some("slow") => Battery::Slow,
            Some("play") => Battery::Play,
            _ => Battery::Rest,
        };
        let renderer = match conf.word("renderer", &["auto", "gl", "cairo"]).as_deref() {
            Some("gl") => Renderer::Gl,
            Some("cairo") => Renderer::Cairo,
            _ => Renderer::Auto,
        };
        Settings {
            whose,
            shuffle: conf.word("order", &["turn", "shuffle"]).as_deref() == Some("shuffle"),
            change: conf.number("change", 0..=1440).unwrap_or(0),
            fit,
            battery,
            renderer,
            keep: conf.word("switch", &["theme", "keep"]).as_deref() == Some("keep"),
        }
    }
}
