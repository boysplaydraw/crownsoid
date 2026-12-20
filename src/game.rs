use super::*;

// A title alone is not a launch key: multiple stores can publish the same game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Game {
    pub id: Option<u64>,
    pub name: String,
    pub store: String,
    #[cfg(windows)]
    pub cover:String,
    pub genre: String,
    pub publisher: String,
    pub description: String,
}
fn plain(raw: &str, limit: usize) -> String {
    let mut text = String::new();
    let mut inside = false;
    for c in raw.chars().take(limit * 4) {
        match c {
            '<' => inside = true,
            '>' if inside => {
                inside = false;
                text.push(' ')
            }
            _ if !inside && (!c.is_control() || c.is_whitespace()) => text.push(c),
            _ => (),
        }
    }
    text.replace("&amp;", "&")
        .replace("&nbsp;", " ")
        .replace("&#39;", "’")
        .replace("&quot;", "\"")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(limit)
        .collect()
}
fn names(value: &JsonValue, limit: usize) -> String {
    if value.is_array() {
        return value
            .members()
            .take(5)
            .filter_map(|entry| {
                entry
                    .as_str()
                    .or_else(|| entry["name"].as_str())
                    .or_else(|| entry["title"].as_str())
            })
            .map(|s| plain(s, limit))
            .collect::<Vec<_>>()
            .join(", ");
    }
    plain(
        value
            .as_str()
            .or_else(|| value["name"].as_str())
            .or_else(|| value["title"].as_str())
            .unwrap_or(""),
        limit,
    )
}
impl Game {
    pub fn parse(entry: &JsonValue) -> Self {
        let sources = [
            &entry["application"],
            &entry["app"],
            &entry["game"],
            &entry["item"],
            entry,
        ];
        let id = [
            &["appId", "applicationId", "application_id", "app_id"][..],
            &["id", "gameId"][..],
        ]
        .iter()
        .find_map(|keys| {
            sources.iter().find_map(|obj| {
                keys.iter().find_map(|key| {
                    let v = &obj[*key];
                    v.as_u64()
                        .or_else(|| v.as_str()?.parse().ok())
                        .filter(|id| *id > 0)
                })
            })
        });
        let field = |keys: &[&str], limit| {
            sources
                .iter()
                .find_map(|obj| {
                    keys.iter()
                        .map(|key| names(&obj[*key], limit))
                        .find(|v| !v.is_empty())
                })
                .unwrap_or_default()
        };
        Self {
            id,
            #[cfg(windows)]
            cover:sources.iter().find_map(|v| crate::covers::find(v)).unwrap_or_default(),
            name: field(&["name", "title", "displayName"], 160),
            store: field(&["store", "platform", "platformName", "stores"], 80),
            genre: field(&["genres", "genre", "categories"], 100),
            publisher: field(&["publisher", "publishers", "developer", "developers"], 90),
            description: field(
                &[
                    "description",
                    "shortDescription",
                    "short_description",
                    "summary",
                ],
                2600,
            ),
        }
    }
    pub(super) fn merge(&mut self, other: Self) {
        #[cfg(windows)]
        if !other.cover.is_empty(){self.cover=other.cover;}
        if !other.name.is_empty() {
            self.name = other.name
        }
        if !other.store.is_empty() {
            self.store = other.store
        }
        if !other.publisher.is_empty() {
            self.publisher = other.publisher
        }
        if !other.genre.is_empty() {
            self.genre = other.genre
        }
        if !other.description.is_empty() {
            self.description = other.description
        }
    }
}
#[cfg(test)]
impl From<&str> for Game {
    fn from(s: &str) -> Self {
        Self {
            name: s.into(),
            ..Default::default()
        }
    }
}
#[cfg(test)]
impl PartialEq<&str> for Game {
    fn eq(&self, other: &&str) -> bool {
        self.name == *other
    }
}
pub struct Details {
    pub game: Game,
    pub waiting: bool,
    pub message: Option<&'static str>,
}
pub(super) fn fetch(
    id: u64,
    session: &mut Session,
    mut send: impl FnMut(&str, Option<&str>, Option<&Session>) -> Result<(u16, String)>,
) -> Result<Game> {
    let raw = get_json(
        session,
        &format!("/api/v1/boostore/applications/{id}"),
        &mut false,
        &mut send,
    )?;
    let root = json::parse(&raw).map_err(|_| INVALID)?;
    let game = Game::parse(unwrap(&root));
    if game.id.is_some_and(|v| v != id) || game == Game::default() {
        return Err(INVALID);
    }
    Ok(game)
}
impl Account {
    pub fn inspect(&mut self, index: usize) {
        let Some(game) = self.view(self.selected).games.get(index).cloned() else {
            return;
        };
        let waiting = game.id.is_some();
        self.details = Some(Details {
            game,
            waiting,
            message: if waiting {
                None
            } else {
                Some("Bu kayıtta Boosteroid oyun kimliği yok.")
            },
        });
    }
}
#[test]
fn game_identity_and_metadata() {
    let mut game = Game::parse(
        &json::parse(r#"{"id":400,"application":{"id":"73","name":"Game"},"store":{"name":"PC"}}"#)
            .unwrap(),
    );
    assert_eq!(game.id, Some(73));
    let mut s = Session::parse(r#"{"access_token":"unit"}"#, None).unwrap();
    game.merge(fetch(73,&mut s,|path,_,_|{
        assert_eq!(path,"/api/v1/boostore/applications/73");
        Ok((200,r#"{"data":{"id":73,"description":"<p>One &amp; two</p>","genres":[{"name":"Sport"}]}}"#.into()))
    }).unwrap());
    assert_eq!(game.description, "One & two");
    assert_eq!(game.store, "PC");
    assert_eq!(game.genre, "Sport");
    assert!(fetch(73, &mut s, |_, _, _| Ok((200, r#"{"id":99}"#.into()))).is_err());
}

#[test]
fn card_selection_and_late_detail_reply() {
    use crate::{layout, Action, App, CONTENT, MY};
    let mut a = App::default();
    let user = Session::parse(r#"{"access_token":"unit"}"#, None).unwrap();
    a.account.session = Some(user.clone());
    let mut list = vec![Game::from("Other"); 8];
    list.extend(titles(r#"[{"id":22,"appId":51,"name":"Same"},{"id":24,"appId":52,"name":"Same"},{"title":"Missing"}]"#).unwrap());
    a.account.library = Some(list);
    a.go(MY);
    a.offset = 8;
    let b = layout(&mut a);
    a.act(b[CONTENT + 1].2);
    assert_eq!(a.account.details.as_ref().unwrap().game.id, Some(52));
    let b = layout(&mut a);
    assert!(matches!(b[a.focus].2, Action::Back));
    #[cfg(windows)]
    {
        assert!(b.iter().any(|b| matches!(b.2, Action::CheckStream)));
        assert!(b.iter().any(|b| matches!(b.2, Action::Play)));
        a.act(Action::Play);
        assert_eq!(a.launch, Some(52));
    }
    a.act(Action::Back);
    assert_eq!((a.focus, a.offset), (CONTENT + 1, 8));
    a.act(Action::Info(8));
    let (tx, rx) = channel();
    a.account.pending = Some(rx);
    tx.send(Ok(Reply::Info(user, 52, Ok(Game::from("Too late")), false)))
        .unwrap();
    a.account.poll();
    assert_eq!(a.account.details.as_ref().unwrap().game.name, "Same");
    assert!(a.account.details.as_ref().unwrap().waiting);
    a.act(Action::Back);
    a.act(Action::Info(10));
    assert!(!a.account.details.as_ref().unwrap().waiting);
    #[cfg(windows)]
    assert!(!layout(&mut a)
        .iter()
        .any(|b| matches!(b.2, Action::CheckStream)));
    a.go(crate::INSTALL);
    assert!(a.account.details.is_none());
}
