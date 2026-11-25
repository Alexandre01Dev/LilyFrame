//! How deep an SVG nests before reading (`natural`) or drawing (`render`) it overflows a thread of 1 MiB:
//! `svg_depth <groups> natural|render`.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n: usize = a[1].parse().unwrap();
    let mode = a.get(2).cloned().unwrap_or_else(|| "natural".into());
    let svg = format!("<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'>{}<rect width='8' height='8'/>{}</svg>", "<g>".repeat(n), "</g>".repeat(n));
    let run = move || match mode.as_str() {
        "natural" => println!("{n} natural: {:?}", lilyframe_svg::natural_size(&svg)),
        _ => println!("{n} render: {:?}", lilyframe_svg::render(&svg, 8, 8).map(|p| p.len())),
    };
    std::thread::Builder::new().stack_size(1 << 20).spawn(run).unwrap().join().unwrap();
}
