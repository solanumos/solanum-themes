use solanum_common::words::t;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Colour,
    Mode,
    Contrast,
    Face,
    Size,
    Icons,
    Cursor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    pub key: &'static str,
    pub kind: Kind,
    pub section: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub short: bool,
}

const COLOURS: &str = "Colours";
const STYLE: &str = "Style";
const TERMINAL: &str = "Terminal";
const FACES: &str = "Faces";
const SETS: &str = "Icons and pointer";

const fn field(
    section: &'static str,
    kind: Kind,
    key: &'static str,
    label: &'static str,
    help: &'static str,
) -> Field {
    Field {
        key,
        kind,
        section,
        label,
        help,
        short: false,
    }
}

const fn colour(key: &'static str, label: &'static str, help: &'static str) -> Field {
    field(COLOURS, Kind::Colour, key, label, help)
}

const fn terminal(key: &'static str, label: &'static str, help: &'static str) -> Field {
    field(TERMINAL, Kind::Colour, key, label, help)
}

const fn bright(key: &'static str, label: &'static str, help: &'static str) -> Field {
    Field {
        short: true,
        ..terminal(key, label, help)
    }
}

pub const FIELDS: [Field; 34] = [
    colour("bg", "Background", "Behind windows and the terminal"),
    colour("fg", "Text", "What you read, and your window's edge"),
    colour("fg-2", "Quiet text", "Captions, hints, what matters less"),
    colour("raise", "Panels", "The bar, sidebars, notifications"),
    colour("line", "Lines", "Rules, and other windows' edges"),
    colour("dim", "Shade", "What's pointed at, or switched off"),
    colour("accent", "Accent", "The row you're on, and links"),
    field(
        STYLE,
        Kind::Mode,
        "mode",
        "Light or dark",
        "The look apps wear",
    ),
    field(
        STYLE,
        Kind::Contrast,
        "contrast",
        "High contrast",
        "Text needs 7:1 instead of 4.5:1",
    ),
    terminal("color0", "Black", "Often the same as the background"),
    terminal("color1", "Red", "Errors, and lines a change takes out"),
    terminal(
        "color2",
        "Green",
        "Programs in a list, and lines a change adds",
    ),
    terminal("color3", "Yellow", "Warnings"),
    terminal("color4", "Blue", "Folders in a list"),
    terminal("color5", "Magenta", "Pictures in a list"),
    terminal("color6", "Cyan", "Links in a list"),
    terminal("color7", "White", "Text in programs that name its colour"),
    terminal(
        "color8",
        "Bright black",
        "Comments, and what the shell suggests",
    ),
    bright("color9", "Bright red", "Red where a program asks for bold"),
    bright(
        "color10",
        "Bright green",
        "Green where a program asks for bold",
    ),
    bright(
        "color11",
        "Bright yellow",
        "Yellow where a program asks for bold",
    ),
    bright(
        "color12",
        "Bright blue",
        "Blue where a program asks for bold",
    ),
    bright(
        "color13",
        "Bright magenta",
        "Magenta where a program asks for bold",
    ),
    bright(
        "color14",
        "Bright cyan",
        "Cyan where a program asks for bold",
    ),
    bright(
        "color15",
        "Bright white",
        "White where a program asks for bold",
    ),
    field(
        FACES,
        Kind::Face,
        "display",
        "Display face",
        "The bar, titles and labels",
    ),
    field(
        FACES,
        Kind::Size,
        "display-size",
        "Display size",
        "In pixels. Departure Mono is sharp at 11, 22 and 33",
    ),
    field(
        FACES,
        Kind::Size,
        "display-size-large",
        "Title size",
        "In pixels, for titles in the display face",
    ),
    field(
        FACES,
        Kind::Face,
        "body",
        "Body face",
        "What you read in Solanum's windows and notifications",
    ),
    field(FACES, Kind::Size, "body-size", "Body size", "In pixels"),
    field(
        FACES,
        Kind::Face,
        "code",
        "Code face",
        "The terminal, where every letter is as wide as the next",
    ),
    field(FACES, Kind::Size, "code-size", "Code size", "In pixels"),
    field(
        SETS,
        Kind::Icons,
        "icons",
        "Icons",
        "The icons of GTK and Qt apps, changed with the theme",
    ),
    field(
        SETS,
        Kind::Cursor,
        "cursor",
        "Pointer",
        "The pointer's look, unless you picked one in Settings",
    ),
];

pub fn find(key: &str) -> Option<&'static Field> {
    FIELDS.iter().find(|field| field.key == key)
}

impl Field {
    pub fn option(&self, value: &str) -> String {
        let label = match (self.kind, value) {
            (Kind::Mode, "dark") => "Dark",
            (Kind::Mode, _) => "Light",
            (Kind::Contrast, "") => "Off",
            (Kind::Contrast, _) => "On",
            (Kind::Icons | Kind::Cursor, "") => "Leave yours",
            _ => return value.to_string(),
        };
        t(label, &[])
    }
}
