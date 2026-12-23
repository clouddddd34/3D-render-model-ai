use image::RgbaImage;

fn similar_color(a: image::Rgba<u8>, b: image::Rgba<u8>, tolerance: u8) -> bool {
    (0..3).all(|channel| a[channel].abs_diff(b[channel]) <= tolerance)
}

pub(crate) fn remove_uniform_background(image: &mut RgbaImage) {
    let (width, height) = image.dimensions();
    // Give each edge equal weight and sample away from corners. A screenshot frame
    // can occupy one edge without matching the background behind the subject.
    let samples: Vec<_> = (0..32)
        .flat_map(|i| {
            let x = ((2 * i + 1) as u64 * width as u64 / 64) as u32;
            let y = ((2 * i + 1) as u64 * height as u64 / 64) as u32;
            [(x, 0), (x, height - 1), (0, y), (width - 1, y)]
        })
        .map(|(x, y)| *image.get_pixel(x, y))
        .collect();
    let votes = |color| {
        samples
            .iter()
            .filter(|&&pixel| similar_color(pixel, color, 12))
            .count()
    };
    let background = *samples.iter().max_by_key(|&&color| votes(color)).unwrap();
    if votes(background) < samples.len() / 2 {
        return;
    }

    // Trim thin, uniform screenshot borders only when they lead to the matte.
    for (length, depth, vertical, reverse) in [
        (height, width, true, false),
        (height, width, true, true),
        (width, height, false, false),
        (width, height, false, true),
    ] {
        let point = |offset, index| {
            let offset = if reverse { depth - 1 - offset } else { offset };
            if vertical {
                (offset, index)
            } else {
                (index, offset)
            }
        };
        let pixel_at = |image: &RgbaImage, offset, index| {
            let (x, y) = point(offset, index);
            *image.get_pixel(x, y)
        };
        let frame_color = pixel_at(image, 0, length / 2);
        if similar_color(frame_color, background, 24) {
            continue;
        }
        let matches = |offset, color, tolerance| {
            (0..32)
                .filter(|&sample| {
                    let position = ((2 * sample + 1) as u64 * length as u64 / 64) as u32;
                    similar_color(pixel_at(image, offset, position), color, tolerance)
                })
                .count()
        };
        for offset in 0..(depth / 20).min(32) {
            if matches(offset, frame_color, 16) >= 30 {
                continue;
            }
            if offset > 0 && matches(offset, background, 24) >= 24 {
                for row in 0..offset {
                    for index in 0..length {
                        let (x, y) = point(row, index);
                        image.get_pixel_mut(x, y)[3] = 0;
                    }
                }
            }
            break;
        }
    }

    let mut stack = Vec::new();
    for x in 0..width {
        stack.extend([(x, 0), (x, height - 1)]);
    }
    for y in 0..height {
        stack.extend([(0, y), (width - 1, y)]);
    }
    while let Some((x, y)) = stack.pop() {
        let pixel = image.get_pixel_mut(x, y);
        if pixel[3] == 0 || !similar_color(*pixel, background, 24) {
            continue;
        }
        pixel[3] = 0;
        if x > 0 {
            stack.push((x - 1, y));
        }
        if y > 0 {
            stack.push((x, y - 1));
        }
        if x + 1 < width {
            stack.push((x + 1, y));
        }
        if y + 1 < height {
            stack.push((x, y + 1));
        }
    }
}

#[test]
fn screenshot_border_does_not_become_the_background_sample() {
    use image::Rgba;
    let mut image = RgbaImage::from_pixel(100, 100, Rgba([190, 188, 189, 255]));
    for y in 0..100 {
        for x in 0..3 {
            image.put_pixel(x, y, Rgba([18, 19, 20, 255]));
        }
    }
    for y in 20..80 {
        for x in 42..58 {
            image.put_pixel(x, y, Rgba([91, 35, 42, 255]));
        }
    }
    remove_uniform_background(&mut image);
    assert_eq!(image.pixels().filter(|p| p[3] > 0).count(), 16 * 60);
}
