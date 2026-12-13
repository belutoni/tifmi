use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageTarget {
    All,
    /// 1-based single page (`1` = first page, `43` = 43rd page).
    Page(usize),
    /// 1-based inclusive page range (`40..=45` = pages 40 through 45).
    Range(RangeInclusive<usize>),
}

pub fn download_drive_pages(
    client: &reqwest::blocking::Client,
    drive_url: &str,
    target: PageTarget,
    width_px: u32,
    output_dir: &Path,
) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    match &target {
        PageTarget::Page(0) => {
            return Err("PageTarget::Page is 1-based (use Page(1) for the first page)".into());
        }
        PageTarget::Range(r) if r.is_empty() => {
            return Err("PageTarget::Range cannot be empty".into());
        }
        PageTarget::Range(r) if *r.start() == 0 => {
            return Err("PageTarget::Range is 1-based (start at 1 or higher)".into());
        }
        _ => {}
    }

    std::fs::create_dir_all(output_dir)?;

    let Some(file_id) = extract_drive_file_id(drive_url) else {
        return Err("Could not extract Drive file ID from URL".into());
    };
    let viewer_url = format!("https://drive.google.com/file/d/{file_id}/view");

    // 1. Fetch `/view` HTML and extract the `texmex` `/viewer/upload?ds=...` URL
    let view_resp = client.get(&viewer_url).send()?;
    let cookies = collect_cookies(&view_resp);
    let raw_html = view_resp.text()?;
    let html = unescape_js_string(&raw_html);

    let Some(upload_url) = extract_texmex_upload_url(&html) else {
        return Err("Could not find /viewer/upload? URL in itemJson".into());
    };

    // 2. POST to `/viewer/upload` and read the returned `"meta"` and `"img"` relative URLs
    let mut upload_req = client
        .post(&upload_url)
        .header(reqwest::header::ORIGIN, "https://drive.google.com")
        .header(reqwest::header::REFERER, &viewer_url)
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded;charset=UTF-8",
        )
        .header("X-Same-Domain", "1")
        .body("");

    if !cookies.is_empty() {
        upload_req = upload_req.header(reqwest::header::COOKIE, &cookies);
    }

    let upload_resp = upload_req.send()?;
    let upload_status = upload_resp.status();
    let upload_body = upload_resp.text()?;
    let clean_upload_json = upload_body.trim_start_matches(")]}'").trim_start();

    let Some(meta_rel) = extract_json_string_field(clean_upload_json, "meta") else {
        return Err(
            format!("HTTP {upload_status}: missing 'meta' field in {clean_upload_json}").into(),
        );
    };
    let Some(img_rel) = extract_json_string_field(clean_upload_json, "img")
        .or_else(|| extract_json_string_field(clean_upload_json, "page"))
    else {
        return Err(
            format!("HTTP {upload_status}: missing 'img' field in {clean_upload_json}").into(),
        );
    };

    let meta_url = resolve_viewer_endpoint(&meta_rel);
    let img_base_url = resolve_viewer_endpoint(&img_rel);

    // 3. Call `/viewer/meta` to initialize the session and read total page count
    let mut meta_req = client
        .get(&meta_url)
        .header(reqwest::header::REFERER, &viewer_url)
        .header("X-Same-Domain", "1");
    if !cookies.is_empty() {
        meta_req = meta_req.header(reqwest::header::COOKIE, &cookies);
    }

    let meta_body = meta_req.send()?.text()?;
    let clean_meta_json = meta_body.trim_start_matches(")]}'").trim_start();
    let total_pages = ["pages", "numPages", "pageCount", "totalPages"]
        .into_iter()
        .find_map(|k| extract_json_usize_field(clean_meta_json, k));

    if let Some(total) = total_pages {
        match &target {
            PageTarget::Page(n) if *n > total => {
                return Err(
                    format!("Requested page {n}, but PDF only has {total} pages").into(),
                );
            }
            PageTarget::Range(r) if *r.end() > total => {
                return Err(format!(
                    "Requested up to page {}, but PDF only has {total} pages",
                    r.end()
                )
                .into());
            }
            _ => {}
        }
    }

    // 4. Build the 0-based index range from `PageTarget` and fetch only those page(s)
    let page_indices = match &target {
        PageTarget::All => 0..total_pages.unwrap_or(500),
        PageTarget::Page(page_num) => (*page_num - 1)..*page_num,
        PageTarget::Range(range) => (*range.start() - 1)..*range.end(),
    };

    let mut saved_paths = Vec::new();

    for page_index in page_indices {
        let page_url = format!("{img_base_url}&page={page_index}&w={width_px}");

        let mut img_req = client
            .get(&page_url)
            .header(reqwest::header::REFERER, &viewer_url)
            .header("X-Same-Domain", "1")
            .header(reqwest::header::ACCEPT, "image/webp,image/png,*/*");
        if !cookies.is_empty() {
            img_req = img_req.header(reqwest::header::COOKIE, &cookies);
        }

        let resp = img_req.send()?;
        let status = resp.status();
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();

        if !status.is_success() || !content_type.starts_with("image/") {
            if !matches!(target, PageTarget::All) || saved_paths.is_empty() {
                return Err(format!(
                    "Page {} failed with HTTP {status} ('{content_type}') from {page_url}",
                    page_index + 1
                )
                .into());
            }
            break;
        }

        let bytes = resp.bytes()?;
        let ext = extension_for_mime(&content_type);
        let page_num = page_index + 1;
        let file_path = output_dir.join(format!("page_{page_num:02}.{ext}"));
        std::fs::write(&file_path, &bytes)?;

        println!(
            "Saved {} ({} bytes, {content_type})",
            file_path.display(),
            bytes.len()
        );
        saved_paths.push(file_path);
    }

    Ok(saved_paths)
}

fn extract_drive_file_id(url: &str) -> Option<&str> {
    let marker = "drive.google.com/file/d/";
    let start = url.find(marker)? + marker.len();
    let after_d = &url[start..];
    let id_end = after_d.find(['/', '?', '#']).unwrap_or(after_d.len());
    let file_id = &after_d[..id_end];
    (!file_id.is_empty()).then_some(file_id)
}

fn unescape_js_string(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            match bytes[i + 1] {
                b'/' => {
                    out.push(b'/');
                    i += 2;
                    continue;
                }
                b'"' => {
                    out.push(b'"');
                    i += 2;
                    continue;
                }
                b'x' if i + 3 < bytes.len() => {
                    if let Ok(hex) = std::str::from_utf8(&bytes[i + 2..i + 4]) {
                        if let Ok(val) = u8::from_str_radix(hex, 16) {
                            out.push(val);
                            i += 4;
                            continue;
                        }
                    }
                }
                b'u' if i + 5 < bytes.len() => {
                    if let Ok(hex) = std::str::from_utf8(&bytes[i + 2..i + 6]) {
                        if let Ok(code) = u32::from_str_radix(hex, 16) {
                            if let Some(ch) = char::from_u32(code) {
                                let mut buf = [0u8; 4];
                                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                                i += 6;
                                continue;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        out.push(bytes[i]);
        i += 1;
    }

    String::from_utf8_lossy(&out).into_owned()
}

fn collect_cookies(resp: &reqwest::blocking::Response) -> String {
    resp.headers()
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|s| s.split(';').next())
        .collect::<Vec<_>>()
        .join("; ")
}

fn extract_texmex_upload_url(html: &str) -> Option<String> {
    let marker = "https://drive.google.com/viewer/upload?";
    let start = html.find(marker)?;
    let end = html[start..]
        .find(['"', '\'', ' ', '\n', '\r'])
        .map(|p| p + start)?;
    Some(html[start..end].to_string())
}

fn extract_json_string_field(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let key_pos = json.find(&needle)?;
    let after_key = &json[key_pos + needle.len()..];
    let colon_pos = after_key.find(':')?;
    let after_colon = after_key[colon_pos + 1..].trim_start();
    let after_quote = after_colon.strip_prefix('"')?;
    let end_quote = after_quote.find('"')?;
    Some(after_quote[..end_quote].to_string())
}

fn extract_json_usize_field(json: &str, key: &str) -> Option<usize> {
    let needle = format!("\"{key}\"");
    let key_pos = json.find(&needle)?;
    let after_key = &json[key_pos + needle.len()..];
    let colon_pos = after_key.find(':')?;
    let after_colon = after_key[colon_pos + 1..].trim_start();
    let digits: String = after_colon
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

fn resolve_viewer_endpoint(rel_or_abs: &str) -> String {
    if rel_or_abs.starts_with("https://") {
        rel_or_abs.to_string()
    } else if rel_or_abs.starts_with('/') {
        format!("https://drive.google.com{rel_or_abs}")
    } else {
        format!("https://drive.google.com/viewer/{rel_or_abs}")
    }
}

fn extension_for_mime(mime: &str) -> &'static str {
    if mime.contains("webp") {
        "webp"
    } else if mime.contains("png") {
        "png"
    } else if mime.contains("jpeg") || mime.contains("jpg") {
        "jpg"
    } else {
        "bin"
    }
}