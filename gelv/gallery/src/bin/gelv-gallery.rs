//! `gelv-gallery` 应用入口：打开真实窗口运行组件陈列室（独立开发期工具，不接入产品包）。
//!
//! 运行：`cargo run -p gelv-gallery -- --profile dark --scale 1.25 --section actions`；
//! `--list` 打印分节与场景矩阵，`--help` 打印用法。

use gelv_gallery::cli::{GalleryCli, help_text, listing_text};
use gelv_gallery::scene::GalleryScene;
use gelv_gallery::state::{initial_state, update};
use gelv_gallery::theme_loader::load_theme;
use gelv_gallery::view::view;
use gelv_ui::ViewHost;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match GalleryCli::parse(args) {
        Ok(cli) => cli,
        Err(error) => {
            eprintln!("gelv-gallery: {error}");
            eprintln!();
            eprintln!("{}", help_text());
            std::process::exit(2);
        }
    };
    if cli.help {
        println!("{}", help_text());
        return;
    }
    if cli.list {
        println!("{}", listing_text());
        return;
    }
    let scene = GalleryScene::new(cli.profile, cli.app_scale, cli.section);
    let theme = match load_theme(cli.profile) {
        Ok(theme) => theme,
        Err(error) => {
            eprintln!("gelv-gallery: 准备主题失败：{error}");
            std::process::exit(1);
        }
    };
    let state = match initial_state(scene, cli.reduced_motion) {
        Ok(state) => state,
        Err(error) => {
            eprintln!("gelv-gallery: 初始化陈列室状态失败：{error}");
            std::process::exit(1);
        }
    };
    let result = ViewHost::new(theme, state, view, update)
        .with_app_scale(cli.app_scale.factor())
        .with_reduced_motion(cli.reduced_motion)
        .run();
    if let Err(error) = result {
        eprintln!("gelv-gallery: 运行陈列室失败：{error}");
        std::process::exit(1);
    }
}
