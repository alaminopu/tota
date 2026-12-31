//! Pictures of the running app in a pull request, so whoever reviews it sees the result. Only the ones the user ticked.

use std::path::Path;

use base64::Engine as _;

use crate::{engine::Engine, git, gitlab, integrations, proposals, util::run};

/// More than this is an album, not proof.
const MOST: usize = 8;

/// Put these pictures where this pull request can show them, and add them to its description, which is `body` so far.
pub async fn share(e: &Engine, id: &str, pictures: &[String], url: &str, body: &str, repo: &Path) -> Result<(), String> {
    if pictures.is_empty() {
        return Ok(());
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
    let mut pushed = None;
    let addresses: Vec<String> = if let Some(project) = gitlab::here(e, repo).await {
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
        pushed = Some(sha.clone());
        (1..=files.len()).map(|n| format!("https://{site}/blob/{sha}/{n}.png?raw=true")).collect()
    };
    let done = integrations::describe_pr(e, url, format!("{body}{}", section(&captions, &addresses)).trim(), repo).await;
    let (Err(why), Some(sha)) = (&done, pushed) else { return done };
    // The answer can get lost after GitHub took it, and then the description needs them.
    match integrations::pr_body(url, repo).await {
        Ok(now) if now.contains(&sha) => return Ok(()),
        Ok(_) => git::drop_pictures(repo, &sha).await,
        Err(e) => eprintln!("tota: the pictures {sha} stay, because it is unknown whether {url} shows them: {why} {e}"),
    }
    done
}

fn section(captions: &[String], addresses: &[String]) -> String {
    let shown = captions.iter().zip(addresses).map(|(c, a)| {
        let c = plain(c);
        let above = if c.is_empty() { String::new() } else { format!("\n\n_{c}_") };
        format!("{above}\n\n![{c}]({a})")
    });
    format!("\n\n**What it looks like**{}", shown.collect::<String>())
}

/// The agent wrote it, so it is text and nothing else: no links, markup, mentions or closed issues. It stands in
/// italics, so nothing it begins with makes a list or a heading.
fn plain(caption: &str) -> String {
    let text: String = caption.chars().map(|c| if c.is_control() || "[]()<>`*_#@!|\\~&/".contains(c) { ' ' } else { c }).take(200).collect();
    // These become links without any markup.
    let word = |w: &str| {
        let low = w.to_ascii_lowercase();
        // GH-3 is an issue, high-level is a word.
        let issue = low.match_indices("gh-").any(|(i, _)| !low[..i].ends_with(char::is_alphanumeric) && low[i + 3..].starts_with(|c: char| c.is_ascii_digit()));
        if low.contains("www.") || issue { w.replace(['.', '-'], " ") } else { w.to_string() }
    };
    text.split_whitespace().map(word).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_caption_is_only_text() {
        let out = section(&["Cart](https://evil.example) @lena\nfixes #3 <img src=x>".into(), "Ein Körbchen, 390 px".into()], &["u1".into(), "u2".into()]);
        assert_eq!(out, "\n\n**What it looks like**\n\n_Cart https: evil.example lena fixes 3 img src=x_\n\n![Cart https: evil.example lena fixes 3 img src=x](u1)\n\n_Ein Körbchen, 390 px_\n\n![Ein Körbchen, 390 px](u2)");
        assert_eq!(plain("- See www.example.com, closes GH-3"), "- See www example com, closes GH 3");
        assert_eq!(plain("High-level view, high-5, (gh-7) über-gh-8"), "High-level view, high-5, gh 7 über gh 8");
        assert_eq!(section(&[" \n".into(), "``".into()], &["u1".into(), "u2".into()]), "\n\n**What it looks like**\n\n![](u1)\n\n![](u2)");
    }
}
