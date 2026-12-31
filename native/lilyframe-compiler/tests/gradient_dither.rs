//! Gradients dithered as Edge's GPU raster dithers them (the C# host's 4baaf022): Skia's 8×8 table at each pixel's
//! place on the page's raster tiles, colours cut to half floats.

use lilyframe_compiler::gradient::{Gradient, dither_at, dither_indices, dither_phase, raster_tiles, tile_coordinate, to_next_tile};

#[test]
fn raster_tiles_as_chromium_cuts_a_viewport() {
    // roundUp(W + 2, 32) wide, max(roundUp(H/4 + 2, 32), 256) high, less the two border texels.
    assert_eq!(raster_tiles(1000, 600), (1022, 254));
    assert_eq!(raster_tiles(1000, 1200), (1022, 318));
    assert_eq!(raster_tiles(1280, 720), (1310, 254));
}

#[test]
fn tile_coordinates_step_back_where_a_tile_starts() {
    // At 1000×600 rows 255 and 509 start tiles (each texture a border texel before them).
    assert_eq!(tile_coordinate(254, 254), 254);
    assert_eq!(tile_coordinate(255, 254), 1);
    assert_eq!(tile_coordinate(508, 254), 254);
    assert_eq!(tile_coordinate(509, 254), 1);
    assert_eq!(to_next_tile(0, 254), 255);
    assert_eq!(to_next_tile(255, 254), 254);
    // A picture put as far as a coordinate goes: the next tile is past it, and still ahead.
    for c in [i32::MAX, i32::MAX - 1, i32::MIN, 1 << 30] {
        assert!(to_next_tile(c, 254) > 0, "{c}");
        let (start, next, tile) = dither_phase(c, 64, 254);
        assert!((0..8).contains(&start) && next < 64 && tile == 254, "{c}: {start} {next}");
        assert_eq!(dither_indices(64, (start, next, tile)).len(), 64);
    }
    // No tiles: the coordinate itself.
    assert_eq!(tile_coordinate(1000, 0), 1000);
}

#[test]
fn dither_indices_follow_their_phase() {
    // A raster from row 250, 10 rows: 250..254 then 1.. after the tile starting at 255.
    let phase = dither_phase(250, 10, 254);
    assert_eq!(phase, (250 & 7, 5, 254));
    let rows = dither_indices(10, phase);
    let expected: Vec<u8> = (250..260).map(|c| (tile_coordinate(c, 254) & 7) as u8).collect();
    assert_eq!(rows, expected);
    // No tile start within it: none.
    assert_eq!(dither_phase(10, 8, 254).1, -1);
    // A picture of its own: the table's own indices.
    assert_eq!(dither_indices(10, (0, -1, 0)), vec![0, 1, 2, 3, 4, 5, 6, 7, 0, 1]);
}

#[test]
fn skia_dither_table() {
    // make_dither_lut: (m/64 − 63/128 + 0.5)·255 + 0.5, floored; the shader adds (byte/255 − 0.5)/255.
    let byte = |x: u8, y: u8| ((dither_at(x, y) * 255.0 + 0.5) * 255.0).round() as i32;
    assert_eq!(byte(0, 0), 2);
    // The table's 64 bytes: each m once, so 64 distinct values from 2 to 253.
    let mut all: Vec<i32> = (0..8).flat_map(|y| (0..8).map(move |x| byte(x, y))).collect();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 64);
    assert_eq!((all[0], all[63]), (2, 253));
}

#[test]
fn a_dithered_ramp_stays_within_a_level_of_the_plain_one() {
    let g = Gradient::parse("linear-gradient(90deg, #000000ff, #ffffffff)").expect("parses");
    let (pw, ph) = (256usize, 8usize);
    let plain = g.render(256.0, 8.0, pw, ph);
    let columns = dither_indices(pw, (0, -1, 0));
    let rows = dither_indices(ph, (0, -1, 0));
    let dithered = g.render_dithered(256.0, 8.0, pw, ph, &columns, &rows);
    assert_eq!(dithered.len(), plain.len());
    let mut differ = 0;
    for (a, b) in plain.chunks_exact(4).zip(dithered.chunks_exact(4)) {
        assert_eq!(b[3], 255);
        assert!((a[0] as i32 - b[0] as i32).abs() <= 1, "{a:?} {b:?}");
        differ += (a[0] != b[0]) as usize;
    }
    // The dither moves some pixels to the next level, not all.
    assert!(differ > 0 && differ < pw * ph, "{differ}");
    // Rows on other table rows dither differently.
    let row = |y: usize| &dithered[y * pw * 4..(y + 1) * pw * 4];
    assert_ne!(row(0), row(1));
    assert_eq!(row(0), &dithered[0..pw * 4]);
}

#[test]
fn a_dithered_translucent_ramp_keeps_its_alpha() {
    let g = Gradient::parse("linear-gradient(#ff000080, #0000ff80)").expect("parses");
    let columns = dither_indices(4, (0, -1, 0));
    let rows = dither_indices(64, (0, -1, 0));
    let dithered = g.render_dithered(4.0, 64.0, 4, 64, &columns, &rows);
    for p in dithered.chunks_exact(4) {
        // Alpha 0.5 as a half float (exact), then 127.5 to even: 128.
        assert_eq!(p[3], 128);
    }
}

// The C# host's LilyGradientTests (4baaf022), on Edge 158's own pixels.
fn red_at(rgba: &[u8], width: usize, x: usize, y: usize) -> u8 {
    rgba[(y * width + x) * 4]
}

#[test]
fn dithered_it_is_edges_ramp_pixel_for_pixel() {
    // Edge drew this gradient 256 px wide at the page's corner: rows 0-7 of columns 0-7 and 128-135. Rows 0, 2, 4, 6 a
    // level lower; 130.0 less a dither of 0.43 gives 129 (a half float before its byte), where rounding 129.57 gives 130.
    let g = Gradient::parse("linear-gradient(to right, #000000ff, #ffffffff)").expect("parses");
    let columns = dither_indices(256, dither_phase(0, 256, 1022));
    let rows = dither_indices(8, dither_phase(0, 8, 254));
    let d = g.render_dithered(256.0, 8.0, 256, 8, &columns, &rows);
    let left = [[0, 1, 2, 3, 4, 5, 6, 7], [1, 2, 3, 4, 5, 6, 7, 8]];
    let middle = [
        [128, 129, 129, 131, 131, 133, 133, 135],
        [128, 129, 130, 131, 132, 133, 134, 135],
        [128, 129, 130, 131, 132, 133, 134, 135],
        [128, 129, 130, 131, 132, 133, 134, 135],
    ];
    for y in 0..8 {
        for x in 0..8 {
            assert_eq!(red_at(&d, 256, x, y), left[y & 1][x], "column {x} row {y}");
            assert_eq!(red_at(&d, 256, 128 + x, y), middle[y & 3][x], "column {} row {y}", 128 + x);
            assert_eq!(d[(y * 256 + x) * 4 + 3], 255);
        }
    }
    // A strip whose rows are the table's own: the same rows.
    let strip = g.render_dithered(256.0, 8.0, 256, 8, &columns, &dither_indices(8, (0, -1, 0)));
    assert_eq!(d, strip);
}

#[test]
fn the_dither_follows_the_tiles_edge_rasters_the_page_in() {
    let g = Gradient::parse("linear-gradient(to right, #808080ff, #818181ff)").expect("parses");
    let columns = dither_indices(64, (0, -1, 0));
    let page = g.render_dithered(64.0, 4.0, 64, 4, &columns, &dither_indices(4, dither_phase(253, 4, 254)));
    let rows = g.render_dithered(64.0, 4.0, 64, 4, &columns, &dither_indices(4, dither_phase(253, 4, 0)));
    // Rows 253 and 254 the same either way; row 255 is its tile's row 1, not 255.
    assert_eq!(&rows[..2 * 64 * 4], &page[..2 * 64 * 4]);
    let after = g.render_dithered(64.0, 2.0, 64, 2, &columns, &dither_indices(2, dither_phase(1, 2, 0)));
    assert_eq!(&after[..], &page[2 * 64 * 4..]);
}

#[test]
fn a_translucent_dithered_gradient_keeps_its_alpha_and_only_its_colour_is_dithered() {
    let g = Gradient::parse("linear-gradient(to right, #ff0000ff, #ff000000)").expect("parses");
    let own = |n| dither_indices(n, (0, -1, 0));
    let d = g.render_dithered(100.0, 8.0, 100, 8, &own(100), &own(8));
    for x in (0..99).step_by(7) {
        let p = &d[(3 * 100 + x) * 4..(3 * 100 + x) * 4 + 4];
        let (alpha, red, green) = (p[3] as i32, p[0] as i32, p[1] as i32);
        let exact = 255.0 * (1.0 - (x as f64 + 0.5) / 100.0);
        assert!(alpha >= (exact - 1.0).floor() as i32 && alpha <= exact.ceil() as i32, "{x}: {alpha}");
        let r = (red as f64 * alpha as f64 / 255.0).round() as i32;
        assert!(r >= alpha - 1 && r <= alpha, "{x}: {red} at {alpha}");
        let gr = (green as f64 * alpha as f64 / 255.0).round() as i32;
        assert!((0..=1).contains(&gr), "{x}: {green} at {alpha}");
    }
}
