//! Offline icon pack: upstream Lucide 1.96.0. See android/assets-src/lucide/LICENSE.txt.
use crate::Icons;
use slint::Image;

fn tint(svg: &str, stroke: &str, solid: bool) -> Image {
    let svg = svg.replace("currentColor", stroke);
    let svg = if solid { svg.replace("fill=\"none\"", &format!("fill=\"{stroke}\"")) } else { svg };
    Image::load_from_svg_data(svg.as_bytes()).expect("bundled upstream Lucide SVG must parse")
}

pub fn icons() -> Icons {
    Icons {
        logo: tint(include_str!("../assets-src/lucide/audio-waveform.svg"), "#fff", false),
        search: tint(include_str!("../assets-src/lucide/search.svg"), "#fff", false),
        play: tint(include_str!("../assets-src/lucide/play.svg"), "#fff", true),
        pause: tint(include_str!("../assets-src/lucide/pause.svg"), "#fff", false),
        like: tint(include_str!("../assets-src/lucide/heart.svg"), "#fff", false),
        liked: tint(include_str!("../assets-src/lucide/heart.svg"), "#fff", true),
        tab_wave: tint(include_str!("../assets-src/lucide/waves.svg"), "#fff", false),
        tab_home: tint(include_str!("../assets-src/lucide/house.svg"), "#fff", false),
        tab_concerts: tint(include_str!("../assets-src/lucide/ticket.svg"), "#fff", false),
        tab_collection: tint(include_str!("../assets-src/lucide/library.svg"), "#fff", false),
        chevron_down: tint(include_str!("../assets-src/lucide/chevron-down.svg"), "#fff", false),
        queue: tint(include_str!("../assets-src/lucide/list-music.svg"), "#fff", false),
        share: tint(include_str!("../assets-src/lucide/share-2.svg"), "#fff", false),
        more: tint(include_str!("../assets-src/lucide/ellipsis.svg"), "#fff", false),
        dislike: tint(include_str!("../assets-src/lucide/thumbs-down.svg"), "#fff", false),
        repeat: tint(include_str!("../assets-src/lucide/repeat-2.svg"), "#fff", false),
        repeat_one: tint(include_str!("../assets-src/lucide/repeat-1.svg"), "#fff", false),
        shuffle: tint(include_str!("../assets-src/lucide/shuffle.svg"), "#fff", false),
        shuffle_on: tint(include_str!("../assets-src/lucide/shuffle.svg"), "#D5E983", false),
        lyrics: tint(include_str!("../assets-src/lucide/captions.svg"), "#fff", false),
        download: tint(include_str!("../assets-src/lucide/download.svg"), "#fff", false),
        timer: tint(include_str!("../assets-src/lucide/timer.svg"), "#fff", false),
        sound: tint(include_str!("../assets-src/lucide/sliders-horizontal.svg"), "#fff", false),
        listeners: tint(include_str!("../assets-src/lucide/users-round.svg"), "#fff", false),
        explicit: tint(include_str!("../assets-src/lucide/badge-alert.svg"), "#fff", false),
        info: tint(include_str!("../assets-src/lucide/info.svg"), "#fff", false),
        add: tint(include_str!("../assets-src/lucide/plus.svg"), "#fff", false),
        fullscreen: tint(include_str!("../assets-src/lucide/maximize-2.svg"), "#fff", false),
        arrow_right: tint(include_str!("../assets-src/lucide/chevron-right.svg"), "#fff", false),
        check: tint(include_str!("../assets-src/lucide/check.svg"), "#fff", false),
        sort: tint(include_str!("../assets-src/lucide/arrow-down-wide-narrow.svg"), "#fff", false),
        text: tint(include_str!("../assets-src/lucide/text-align-start.svg"), "#fff", false),
        trailer: tint(include_str!("../assets-src/lucide/clapperboard.svg"), "#fff", false),
        play_small: tint(include_str!("../assets-src/lucide/play.svg"), "#fff", true),
        chart: tint(include_str!("../assets-src/lucide/chart-column-increasing.svg"), "#fff", false),
        book: tint(include_str!("../assets-src/lucide/book-open.svg"), "#fff", false),
        kids: tint(include_str!("../assets-src/lucide/baby.svg"), "#fff", false),
        podcast: tint(include_str!("../assets-src/lucide/podcast.svg"), "#fff", false),
        clip: tint(include_str!("../assets-src/lucide/video.svg"), "#fff", false),
        best: tint(include_str!("../assets-src/lucide/zap.svg"), "#fff", false),
        playlist: tint(include_str!("../assets-src/lucide/list-video.svg"), "#fff", false),
        album: tint(include_str!("../assets-src/lucide/disc-3.svg"), "#fff", false),
        profile: tint(include_str!("../assets-src/lucide/user-round.svg"), "#fff", false),
        logout: tint(include_str!("../assets-src/lucide/log-out.svg"), "#fff", false),
        open: tint(include_str!("../assets-src/lucide/square-arrow-out-up-right.svg"), "#fff", false),
    }
}
