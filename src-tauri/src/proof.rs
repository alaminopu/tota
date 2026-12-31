//! Pictures of the running app in a pull request, so whoever reviews it sees the result. Only the ones the user ticked.

use std::path::Path;

use base64::Engine as _;

use crate::{engine::Engine, git, gitlab, proposals, util::run};

/// More than this is an album, not proof.
const MOST: usize = 8;

/// Put these pictures where the pull request can show them. Gives what to add to its description.
pub async fn share(e: &Engine, id: &str, pictures: &[String], repo: &Path) -> Result<String, String> {
    if pictures.is_empty() {
        return Ok(String::new());
    }
    if pictures.len() > MOST {
        return Err(format!("Choose {MOST} pictures at most."));
    }
    let r = e.get_run(id)?;
    let mut captions = vec![];
    let mut files = vec![];
    for p in pictures {
        let address = e.shot(id, p)?;
        let data = address.split_once(',').map_or("", |(_, d)| d);
        files.push(base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| "A picture could not be read.")?);
        captions.push(r.messages.iter().find(|m| &m.id == p).map(|m| m.text.clone()).unwrap_or_default());
    }
    let addresses = if let Some(project) = gitlab::here(e, repo).await {
        let mut all = vec![];
        for f in files {
            all.push(project.upload(f).await?);
        }
        all
    } else {
        // GitHub has no way to add a picture from outside its website, but shows the ones in the repository
        // to everyone who can see it, also when it is private.
        let remote = run("git", &["remote", "get-url", "origin"], repo).await?;
        let site = proposals::github_repo(&remote).ok_or("Tota can add pictures on GitHub and the connected GitLab only.")?;
        let site = if site.matches('/').count() > 1 { site } else { format!("github.com/{site}") };
        let sha = git::push_pictures(repo, &files).await?;
        (1..=files.len()).map(|n| format!("https://{site}/blob/{sha}/{n}.png?raw=true")).collect()
    };
    Ok(section(&captions, &addresses))
}

fn section(captions: &[String], addresses: &[String]) -> String {
    let shown = captions.iter().zip(addresses).map(|(c, a)| {
        let c = plain(c);
        format!("\n\n{c}\n\n![{c}]({a})")
    });
    format!("\n\n**What it looks like**{}", shown.collect::<String>())
}

/// The agent wrote it, so it is text and nothing else: no links, markup, mentions or closed issues.
fn plain(caption: &str) -> String {
    let text: String = caption.chars().map(|c| if c.is_control() || "[]()<>`*_#@!|\\~&/".contains(c) { ' ' } else { c }).take(200).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_caption_is_only_text() {
        let out = section(&["Cart](https://evil.example) @lena\nfixes #3 <img src=x>".into(), "Ein Körbchen, 390 px".into()], &["u1".into(), "u2".into()]);
        assert_eq!(out, "\n\n**What it looks like**\n\nCart https: evil.example lena fixes 3 img src=x\n\n![Cart https: evil.example lena fixes 3 img src=x](u1)\n\nEin Körbchen, 390 px\n\n![Ein Körbchen, 390 px](u2)");
    }
}
