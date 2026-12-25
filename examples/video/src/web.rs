//! The site held against the web's own: `tests/web.json` is what the web example's modules and pages
//! give, run under bun, their clock held at the same moment.

use std::sync::LazyLock;

use serde_json::{Value, json};
use sokkel_gpui::Zone;

use crate::catalog::{CHANNELS, VIDEOS, Video, channel_by_id, video_by_id};
use crate::clips::{Rendition, cues_of};
use crate::data::Keeps;
use crate::next;
use crate::pages::channel::Sort;
use crate::pages::home::Chip;
use crate::pages::{history, subscriptions, watch};
use crate::search::{self, Order};

static WEB: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../tests/web.json")).expect("JSON"));

const NOW: i64 = 1_794_992_400_000;

fn ids(videos: &[&Video]) -> Value {
    videos.iter().map(|video| video.id).collect()
}

fn keeps() -> Keeps {
    assert_eq!(WEB["now"], NOW);
    Keeps::new(NOW)
}

/// A value with every number a float, as JavaScript has them.
fn plain(value: &Value) -> Value {
    match value {
        Value::Number(number) => json!(number.as_f64()),
        Value::Array(items) => items.iter().map(plain).collect(),
        Value::Object(fields) => fields.iter().map(|(key, one)| (key.clone(), plain(one))).collect(),
        other => other.clone(),
    }
}

#[test]
fn the_catalog_is_the_webs() {
    let channels = CHANNELS.iter().map(|one| {
        json!({
            "id": one.id, "name": one.name, "handle": one.handle, "owner": one.owner,
            "color": one.color.key(), "followers": one.followers, "about": one.about,
            "region": one.region, "started": one.started,
        })
    });
    assert_eq!(channels.collect::<Value>(), WEB["channels"]);
    let videos = VIDEOS.iter().map(|one| {
        let scene = one.scene();
        plain(&json!({
            "id": one.id, "title": one.title, "channel": one.channel().id, "topic": one.topic.id(),
            "scene": format!("{:?}", scene.kind).to_lowercase(), "hue": scene.hue,
            "accent": scene.accent, "duration": one.duration, "days": one.days, "views": one.views,
            "likes": one.likes, "description": one.description, "captions": one.captions,
        }))
    });
    assert_eq!(videos.collect::<Value>(), plain(&WEB["videos"]));
    let seeds = VIDEOS.iter().map(|one| one.scene().seed);
    assert_eq!(seeds.collect::<Value>(), WEB["specs"]);
    let sizes = Rendition::ALL.map(|one| {
        let (width, height) = one.size();
        json!({
            "id": one.key(), "label": one.label(), "width": width, "height": height,
            "bitrate": one.bitrate(),
        })
    });
    assert_eq!(json!(sizes), WEB["renditions"]);
}

#[test]
fn the_captions_come_when_the_webs_do() {
    for video in &VIDEOS {
        let web = WEB["cues"][video.id].as_array().expect("cues");
        let ours: Vec<_> = cues_of(video).collect();
        assert_eq!(ours.len(), web.len());
        for (cue, web) in ours.iter().zip(web) {
            let near = |ours: f64, web: &Value| web.as_f64().is_some_and(|web| (ours - web).abs() < 0.001);
            assert!(near(cue.from, &web[0]) && near(cue.to, &web[1]), "{}", video.id);
        }
    }
}

#[test]
fn the_demo_starts_as_the_webs() {
    let keeps = keeps();
    let seeds = &WEB["seeds"];
    assert_eq!(json!(keeps.follows.rows()), seeds["follows"]);
    let ratings = keeps.ratings.rows().iter();
    let ratings = ratings.map(|row| json!({ "id": row.id, "rating": if row.like { "like" } else { "dislike" } }));
    assert_eq!(ratings.collect::<Value>(), seeds["ratings"]);
    assert_eq!(plain(&json!(keeps.history.rows())), plain(&seeds["history"]));
    assert_eq!(json!(keeps.playlists.rows()), seeds["playlists"]);
    let web = seeds["comments"].as_array().expect("comments");
    let ours = keeps.comments.rows();
    assert_eq!(ours.len(), web.len());
    for (ours, web) in ours.iter().zip(web) {
        let mut web = web.clone();
        if web["reactions"].is_null() {
            web["reactions"] = json!([]);
        }
        assert_eq!(json!(ours), web);
    }
}

#[test]
fn home_and_subscriptions_show_the_webs_videos() {
    let keeps = keeps();
    for chip in Chip::each() {
        let mut videos = next::picked();
        videos.retain(|video| chip.holds(video, &keeps));
        assert_eq!(ids(&videos), WEB["home"][chip.key()], "{}", chip.key());
    }
    let (week, earlier) = subscriptions::latest(&keeps, None);
    assert_eq!(
        json!({ "This week": ids(&week), "Earlier": ids(&earlier) }),
        WEB["subscriptions"]
    );
}

#[test]
fn the_history_falls_in_the_webs_days() {
    let keeps = keeps();
    let days = history::by_day(keeps.recent(), NOW, &Zone::utc()).into_iter();
    let days = days.map(|(day, entries)| {
        let videos: Vec<_> = entries.into_iter().map(|(_, video)| video).collect();
        json!([day, ids(&videos)])
    });
    assert_eq!(days.collect::<Value>(), WEB["history"]);
}

#[test]
fn a_search_finds_what_the_webs_does() {
    for web in WEB["search"].as_array().expect("searches") {
        let query = web["query"].as_str().expect("words");
        for order in Order::ALL {
            assert_eq!(ids(&search::videos(query, order)), web[order.key()], "{query}");
        }
        let channels = |found: Vec<&crate::catalog::Channel>| found.iter().map(|one| one.id).collect::<Value>();
        assert_eq!(channels(search::channels(query)), web["channels"], "{query}");
        let (videos, found) = search::glance(query);
        assert_eq!(videos.len(), web["glanceTotal"], "{query}");
        assert_eq!(ids(&videos[..videos.len().min(6)]), web["glance"], "{query}");
        assert_eq!(channels(found), web["glanceChannels"], "{query}");
    }
}

#[test]
fn what_plays_next_is_the_webs() {
    for video in &VIDEOS {
        assert_eq!(ids(&next::up_next(video)), WEB["upNext"][video.id], "{}", video.id);
    }
    let keeps = keeps();
    let later = keeps.later();
    let after = |id| next::after(video_by_id(id)?, later).map(|video| video.id);
    assert_eq!(after("night-train"), Some("spring-tide"));
    assert_eq!(after("aurora-night"), None);
}

#[test]
fn a_channel_and_the_comments_stand_in_the_webs_order() {
    for (id, web) in WEB["channel"].as_object().expect("channels") {
        let channel = channel_by_id(id).expect("a channel");
        for (sort, key, _) in Sort::EACH {
            let mut videos: Vec<_> = channel.videos().collect();
            sort.put(&mut videos);
            assert_eq!(ids(&videos), web[key], "{id}");
        }
    }
    let keeps = keeps();
    for video in &VIDEOS {
        let here = keeps.comments_on(video);
        let order = |newest| {
            let top = watch::top_of(&here, newest);
            top.into_iter().map(|one| one.id.clone()).collect::<Value>()
        };
        assert_eq!(
            json!({ "top": order(false), "new": order(true) }),
            WEB["comments"][video.id]
        );
    }
    let lists = keeps.lists_by(|list| std::cmp::Reverse(list.updated));
    let lists = lists.into_iter().map(|list| list.id.as_str());
    assert_eq!(lists.collect::<Value>(), WEB["lists"]);
}
