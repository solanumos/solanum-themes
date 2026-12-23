use std::fs;
use std::path::{Path, PathBuf};

use solanum_background::theme;
use solanum_common::theme::Theme;
use solanum_drawn::{Image, draw};
use themes_core::store;

const WIDTH: usize = 3840;
const HEIGHT: usize = 2400;

fn said(error: impl ToString) -> String {
    error.to_string()
}

fn folder(repository: &Path, name: &str) -> Result<PathBuf, String> {
    fs::read_dir(repository.join("package"))
        .map_err(said)?
        .flatten()
        .map(|package| package.path().join("files/usr/share/solanum/themes"))
        .map(|themes| themes.join(name))
        .find(|folder| folder.is_dir())
        .ok_or_else(|| format!("no package holds the theme {name}"))
}

fn indexed(image: &Image) -> Result<Vec<u8>, String> {
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut last = ([0; 3], usize::MAX);
    let mut places = Vec::with_capacity(image.width * image.height);
    for pixel in image.rgb.chunks_exact(3) {
        let colour = [pixel[0], pixel[1], pixel[2]];
        if last.1 == usize::MAX || last.0 != colour {
            let known = palette.iter().position(|other| *other == colour);
            last = (colour, known.unwrap_or(palette.len()));
            if known.is_none() {
                palette.push(colour);
            }
        }
        places.push(u8::try_from(last.1).map_err(|_| "it has more than 256 colours")?);
    }
    let small = palette.len() <= 16;
    let data = if small {
        places
            .chunks(image.width)
            .flat_map(|row| row.chunks(2))
            .map(|two| (two[0] << 4) | two.get(1).unwrap_or(&0))
            .collect()
    } else {
        places
    };
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, image.width as u32, image.height as u32);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_depth(if small {
        png::BitDepth::Four
    } else {
        png::BitDepth::Eight
    });
    encoder.set_palette(palette.concat());
    encoder.set_compression(png::Compression::Best);
    encoder.set_filter(png::FilterType::Up);
    encoder.set_adaptive_filter(png::AdaptiveFilterType::NonAdaptive);
    let mut writer = encoder.write_header().map_err(said)?;
    writer.write_image_data(&data).map_err(said)?;
    writer.finish().map_err(said)?;
    Ok(out)
}

fn main() -> Result<(), String> {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let list = fs::read_to_string(repository.join("drawn/pictures.txt")).map_err(said)?;
    for line in list.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let [name, file, style, seed] = words[..] else {
            return Err(format!("a line needs THEME FILE STYLE SEED: {line}"));
        };
        let folder = folder(&repository, name)?;
        let own = Theme::load(&folder.join("theme.toml")).map_err(said)?;
        let colours = theme::colours(&store::merged(&own)?);
        let image = draw(style, &colours, seed.parse().map_err(said)?, WIDTH, HEIGHT);
        let picture = indexed(&image).map_err(|error| format!("{file}: {error}"))?;
        fs::write(folder.join("backgrounds").join(file), &picture).map_err(said)?;
        println!("{name}/{file}: {} KB", picture.len() / 1000);
    }
    Ok(())
}
