//! AA presentation FIT/FILL scaling and touch coordinate remapping (`AaCarPresentation.kt`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AaDisplayLayout {
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MappedTouchPoint {
    pub x: i32,
    pub y: i32,
}

pub fn compute_aa_display_layout(
    area_w: i32,
    area_h: i32,
    video_w: i32,
    video_h: i32,
    width_margin: i32,
    height_margin: i32,
    fill_mode: bool,
) -> AaDisplayLayout {
    if area_w <= 0 || area_h <= 0 || video_w <= 0 || video_h <= 0 {
        return AaDisplayLayout {
            width: 0,
            height: 0,
        };
    }
    let content_w = (video_w - width_margin).max(1) as f32;
    let content_h = (video_h - height_margin).max(1) as f32;
    let sx = area_w as f32 / content_w;
    let sy = area_h as f32 / content_h;
    let scale = if fill_mode { sx.max(sy) } else { sx.min(sy) };
    AaDisplayLayout {
        width: (video_w as f32 * scale) as i32,
        height: (video_h as f32 * scale) as i32,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn map_aa_touch(
    raw_x: f32,
    raw_y: f32,
    view_w: i32,
    view_h: i32,
    video_w: i32,
    video_h: i32,
    width_margin: i32,
    height_margin: i32,
) -> MappedTouchPoint {
    let content_w = (video_w - width_margin).max(1);
    let content_h = (video_h - height_margin).max(1);
    if view_w <= 0 || view_h <= 0 {
        return MappedTouchPoint { x: 0, y: 0 };
    }
    let full_x = ((raw_x / view_w as f32) * video_w as f32) as i32;
    let full_y = ((raw_y / view_h as f32) * video_h as f32) as i32;
    MappedTouchPoint {
        x: (full_x - width_margin / 2).clamp(0, content_w - 1),
        y: (full_y - height_margin / 2).clamp(0, content_h - 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_mode_with_360_height_margin_fills_1920x720_car_panel() {
        let layout = compute_aa_display_layout(1920, 720, 1920, 1080, 0, 360, false);
        assert_eq!(
            AaDisplayLayout {
                width: 1920,
                height: 1080
            },
            layout
        );
    }

    #[test]
    fn touch_maps_center_of_cropped_view_to_content_center() {
        let pt = map_aa_touch(960.0, 540.0, 1920, 1080, 1920, 1080, 0, 360);
        assert_eq!(MappedTouchPoint { x: 960, y: 360 }, pt);
    }
}
