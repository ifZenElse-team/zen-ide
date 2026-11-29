use std::path::Path;

use zen_mascot::{FRAMES, SIZE, STILL, State, Variant};

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    match args {
        [flag, id, folder] if flag == "--sheet" => sheet(id, Path::new(folder)),
        _ => Err("usage: cargo xtask mascot --sheet <variant> <folder>".to_owned()),
    }
}

fn sheet(id: &str, folder: &Path) -> Result<(), String> {
    let variant = Variant::of(id);
    if variant.id() != id {
        let known: Vec<&str> = Variant::ALL.iter().map(|variant| variant.id()).collect();
        return Err(format!("unknown variant `{id}`; the variants are {}", known.join(", ")));
    }
    std::fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    const GAP: usize = 12;
    let strip = FRAMES * (SIZE * 4 + GAP) + GAP;
    let width = strip.max(GAP + (SIZE + GAP) + (SIZE * 2 + GAP) + (SIZE * 4 + GAP));
    let row = SIZE * 4 + GAP;
    let height = GAP + State::ALL.len() * 2 * row;
    for (name, background) in [("light", [0xF2, 0xF0, 0xEC]), ("dark", [0x2B, 0x2D, 0x30])] {
        let mut canvas: Vec<u8> =
            std::iter::repeat_n([background[0], background[1], background[2], 0xFF], width * height)
                .flatten()
                .collect();
        let mut paint = |grid: &zen_mascot::Grid, scale: usize, left: usize, top: usize| {
            for (y, line) in grid.iter().enumerate() {
                for (x, ink) in line.iter().enumerate() {
                    let Some([r, g, b]) = ink.rgb(variant) else { continue };
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let at = ((top + y * scale + dy) * width + left + x * scale + dx) * 4;
                            canvas[at..at + 4].copy_from_slice(&[r, g, b, 0xFF]);
                        }
                    }
                }
            }
        };
        for (index, state) in State::ALL.into_iter().enumerate() {
            let top = GAP + index * 2 * row;
            let still = zen_mascot::frame(variant, state, STILL);
            let mut left = GAP;
            for scale in [1, 2, 4] {
                paint(&still, scale, left, top);
                left += SIZE * scale + GAP;
            }
            for t in 0..FRAMES {
                paint(&zen_mascot::frame(variant, state, t), 4, GAP + t * (SIZE * 4 + GAP), top + row);
            }
        }
        let path = folder.join(format!("{id}-sheet-{name}.png"));
        let error = |error: png::EncodingError| format!("cannot encode the sheet: {error}");
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, width as u32, height as u32);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().map_err(error)?;
            writer.write_image_data(&canvas).map_err(error)?;
            writer.finish().map_err(error)?;
        }
        std::fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
        println!("{}", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_is_written_in_light_and_dark() {
        let folder = tempfile::tempdir().unwrap();
        sheet("gogarden", folder.path()).unwrap();
        for name in ["gogarden-sheet-light.png", "gogarden-sheet-dark.png"] {
            let bytes = std::fs::read(folder.path().join(name)).unwrap();
            assert!(bytes.starts_with(b"\x89PNG"), "{name}");
        }
        assert!(sheet("nobody", folder.path()).unwrap_err().contains("unknown variant"));
        assert!(run(&[]).unwrap_err().starts_with("usage"));
    }
}
