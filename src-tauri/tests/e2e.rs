use liteforge_lib::discovery;
use liteforge_lib::fingerprint;
use liteforge_lib::installer;
use liteforge_lib::models::{ReleaseChannel, WowFlavor};
use liteforge_lib::providers::curseforge::{CurseForgeClient, ProxiedCfKey};
use liteforge_lib::providers::open_sources;
use liteforge_lib::toc;
use liteforge_lib::updater;
use reqwest::Client;
use std::collections::HashSet;
use std::fs;
use std::sync::Arc;
use tempfile::tempdir;

#[test]
fn e2e_discovers_forever_and_dynamic_flavors() {
    let tmp = tempdir().unwrap();
    let wow_root = tmp.path().join("World of Warcraft");
    fs::create_dir_all(&wow_root).unwrap();
    fs::write(wow_root.join(".build.info"), "Branch!STRING:0\n").unwrap();

    // Standard flavors + new `__forever__` + future unknown `_future_branch_`
    fs::create_dir_all(wow_root.join("_retail_/Interface/AddOns")).unwrap();
    fs::create_dir_all(wow_root.join("_classic_/Interface/AddOns")).unwrap();
    fs::create_dir_all(wow_root.join("__forever__")).unwrap(); // even before Interface/AddOns exists!
    fs::create_dir_all(wow_root.join("_future_branch_/WTF")).unwrap();

    let clients = discovery::discover_clients(&[wow_root.to_string_lossy().to_string()]);
    let dir_names: Vec<String> = clients.iter().map(|c| c.flavor_dir.clone()).collect();

    assert!(dir_names.contains(&"_retail_".to_string()), "missing _retail_: {:?}", dir_names);
    assert!(dir_names.contains(&"_classic_".to_string()), "missing _classic_: {:?}", dir_names);
    assert!(dir_names.contains(&"__forever__".to_string()), "missing __forever__: {:?}", dir_names);
    assert!(
        dir_names.contains(&"_future_branch_".to_string()),
        "missing dynamic _future_branch_: {:?}",
        dir_names
    );

    let forever = clients.iter().find(|c| c.flavor_dir == "__forever__").unwrap();
    assert_eq!(forever.flavor, WowFlavor::Forever);
    assert_eq!(forever.name, "WoW Forever");
    assert!(std::path::Path::new(&forever.addons_path).is_dir());

    let classic = clients.iter().find(|c| c.flavor_dir == "_classic_").unwrap();
    assert_eq!(classic.name, "Classic: Mists of Pandaria");
}

#[tokio::test]
async fn e2e_live_wowinterface_search_details_and_install_into_forever() {
    let http = Client::builder()
        .user_agent("LiteForge-E2E/0.1")
        .build()
        .unwrap();

    // 1. Fetch & parse the ENTIRE live WoWInterface catalog (7,000+ entries)
    let catalog = open_sources::fetch_wowi_catalog(&http)
        .await
        .expect("Live WoWInterface catalog must parse cleanly");
    assert!(
        catalog.len() > 1000,
        "Expected >1000 WoWInterface addons, got {}",
        catalog.len()
    );

    // 2. Strictly filter by WowFlavor::Forever (1.60.x) and verify EVERY returned addon supports 1.60.x
    let empty = HashSet::new();
    let forever_page0 =
        open_sources::search_wowi_catalog(&catalog, "", WowFlavor::Forever, &[], 2, 0, &empty);
    assert!(
        !forever_page0.is_empty(),
        "Expected Forever (1.60.x) compatible addons on WoWInterface"
    );
    for item in &forever_page0 {
        assert!(
            item.game_versions.iter().any(|v| v.starts_with("1.60.")),
            "Addon '{}' returned for Forever lacks 1.60.x gameVersion: {:?}",
            item.name,
            item.game_versions
        );
    }

    // Retail filtering + pagination
    let retail_page0 =
        open_sources::search_wowi_catalog(&catalog, "", WowFlavor::Retail, &[], 2, 0, &empty);
    let retail_page1 =
        open_sources::search_wowi_catalog(&catalog, "", WowFlavor::Retail, &[], 2, 1, &empty);
    assert_eq!(retail_page0.len(), 24);
    assert_eq!(retail_page1.len(), 24);
    assert_ne!(retail_page0[0].external_id, retail_page1[0].external_id);

    let action_bars =
        open_sources::search_wowi_catalog(&catalog, "", WowFlavor::Retail, &[19], 2, 0, &empty);
    assert!(
        !action_bars.is_empty(),
        "Expected Action Bars category (19) results"
    );

    // 3. Fetch live addon details + screenshots for Details! (23056)
    let detail = open_sources::get_wowi_details(&http, "23056")
        .await
        .expect("Live WoWInterface details must parse cleanly");
    assert!(!detail.name.is_empty());
    assert!(!detail.description.is_empty());
    assert!(
        !detail.screenshots.is_empty(),
        "Expected screenshots for WoWInterface addon 23056"
    );

    // 4. Download a REAL 1.60.1 Forever-compatible addon (TomTom 7032) & install into temp __forever__
    let file_detail = open_sources::fetch_wowi_file_detail(&http, "7032")
        .await
        .expect("fetch_wowi_file_detail for TomTom failed");
    let resp = http
        .get(&file_detail.download_uri)
        .header("User-Agent", "LiteForge-E2E/0.1")
        .send()
        .await
        .expect("ZIP download failed");
    assert!(resp.status().is_success(), "Download HTTP {}", resp.status());
    let zip_bytes = resp.bytes().await.unwrap();
    assert!(!zip_bytes.is_empty());

    let tmp = tempdir().unwrap();
    let addons_dir = tmp.path().join("__forever__/Interface/AddOns");
    let installed_folders = installer::extract_addon_zip(&zip_bytes, &addons_dir, &[])
        .expect("ZIP extraction failed");
    assert!(!installed_folders.is_empty());

    // 5. Verify TOC scanning resolves a Forever-compatible TOC (16001) & MurmurHash2 fingerprinting works
    let scanned = toc::scan_addons_dir(&addons_dir, WowFlavor::Forever);
    assert!(
        !scanned.is_empty(),
        "Expected scanned .toc folders after extraction"
    );
    let has_forever_interface = scanned.iter().any(|a| {
        a.interface
            .as_deref()
            .map(|i| i.contains("16001"))
            .unwrap_or(false)
            || a.toc_path
                .to_string_lossy()
                .to_ascii_lowercase()
                .contains("forever")
    });
    assert!(
        has_forever_interface,
        "Expected extracted Forever addon to declare Interface 16001 or _Forever.toc, got: {:?}",
        scanned.iter().map(|a| (&a.folder_name, &a.interface, &a.toc_path)).collect::<Vec<_>>()
    );
    let fp = fingerprint::compute_folder_fingerprint(&scanned[0].path);
    assert!(fp.is_some(), "Expected valid MurmurHash2 fingerprint");

    // 6. Verify clean uninstall removes all extracted folders
    installer::remove_addon_folders(&addons_dir, &installed_folders).unwrap();
    let after_remove = toc::scan_addons_dir(&addons_dir, WowFlavor::Forever);
    assert!(after_remove.is_empty());
}

#[tokio::test]
async fn e2e_live_tukui_and_github_releases() {
    let http = Client::builder()
        .user_agent("LiteForge-E2E/0.1")
        .build()
        .unwrap();

    // 1. Live TukUI / ElvUI search for Forever (ElvUI supports 1.60.1)
    let tukui_results =
        open_sources::search_tukui(&http, "", WowFlavor::Forever, &HashSet::new()).await;
    assert!(
        tukui_results.iter().any(|r| r.external_id == "elvui"),
        "Expected ElvUI (1.60.1) from live TukUI API for Forever"
    );

    // 2. Live GitHub Releases (`BigWigsMods/BigWigs` with `release.json`)
    match open_sources::resolve_github_latest(&http, "BigWigsMods/BigWigs", WowFlavor::Retail).await
    {
        Ok(gh_retail) => {
            assert!(gh_retail.download_url.ends_with(".zip"));
            assert!(!gh_retail.version.is_empty());
        }
        Err(e) if e.contains("403") || e.to_ascii_lowercase().contains("rate limit") => {
            // Skip cleanly if unauthenticated GitHub IP rate limit (60/hr) is temporarily hit
        }
        Err(e) => panic!("Live GitHub BigWigs resolution failed: {}", e),
    }
}

#[tokio::test]
async fn e2e_live_github_app_update_detection() {
    let http = Client::builder()
        .user_agent("LiteForge-E2E/0.1.0")
        .build()
        .unwrap();

    // Simulating an older v0.1.0 install checking against live jruhland/liteforge releases (v0.2.0+)
    let available = match updater::check_github_release(&http, "0.1.0").await {
        Ok(Some(upd)) => upd,
        Ok(None) => panic!("v0.1.0 must detect v0.2.0+ as an available update"),
        Err(e) if e.contains("403") || e.to_ascii_lowercase().contains("rate limit") => return, // unauthenticated GitHub rate limit
        Err(e) => panic!("GitHub release update check failed: {}", e),
    };

    assert!(
        updater::is_newer_version("0.1.0", &available.latest_version),
        "Expected version newer than 0.1.0, got {}",
        available.latest_version
    );
    assert!(
        available.release_url.contains("github.com/jruhland/liteforge/releases"),
        "Expected GitHub release URL, got {}",
        available.release_url
    );

    // Simulating an already up-to-date install
    match updater::check_github_release(&http, "99.0.0").await {
        Ok(none) => assert!(none.is_none(), "v99.0.0 should not report an update"),
        Err(e) if e.contains("403") || e.to_ascii_lowercase().contains("rate limit") => return,
        Err(e) => panic!("GitHub release check failed for high version: {}", e),
    }
}

#[tokio::test]
async fn e2e_live_curseforge_forever_search_and_download_url() {
    let http = Client::builder()
        .user_agent("LiteForge-E2E/0.2")
        .build()
        .unwrap();
    let cf = match std::env::var("CURSEFORGE_API_KEY") {
        Ok(k) if !k.trim().is_empty() => CurseForgeClient::new(http, k),
        _ => CurseForgeClient::with_proxied_key(
            http.clone(),
            Arc::new(ProxiedCfKey::new(http)),
            None,
        ),
    };

    // 1. Verify exact live CurseForge version type IDs
    assert_eq!(
        cf.resolve_version_type_id(WowFlavor::Forever).await.unwrap(),
        88568
    );
    assert_eq!(
        cf.resolve_version_type_id(WowFlavor::Retail).await.unwrap(),
        517
    );
    assert_eq!(
        cf.resolve_version_type_id(WowFlavor::Classic).await.unwrap(),
        79434
    );

    // 2. Search popular WoW Forever addons on CurseForge (including restricted top addons!)
    let empty = HashSet::new();
    let results = cf
        .search("", WowFlavor::Forever, 2, &[], 0, &empty, ReleaseChannel::Release)
        .await
        .expect("Live CurseForge Forever search failed");
    assert!(
        !results.is_empty(),
        "Expected WoW Forever addons on CurseForge"
    );
    assert!(
        results.iter().any(|r| !r.allow_mod_distribution && r.manual_download_url.is_some()),
        "Expected restricted CurseForge addons (e.g. Auctionator, Details!, DBM) to appear in search instead of being silently hidden"
    );

    // 3. Verify direct-distribution result has a real downloadable file URL
    let first = results
        .iter()
        .find(|r| r.allow_mod_distribution)
        .expect("Expected at least one direct-download addon in top results");
    let mod_id: u32 = first.external_id.parse().unwrap();
    let file_id: u32 = first.latest_file_id.as_ref().unwrap().parse().unwrap();
    let cf_file = cf
        .get_file(mod_id, file_id)
        .await
        .expect("Live CurseForge get_file failed");
    assert!(
        cf_file.download_url.is_some(),
        "Expected direct download URL for '{}'",
        first.name
    );
}
