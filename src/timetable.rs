/*
<li>
    <a href="https://bit.ly/4yYWVEm" target="_blank" rel="noreferrer noopener">Orarul grupelor</a> 
    <strong>(actualizat 06.12.2026, ora 12:30)</strong>
</li>

Rules:
    * <strong> could be missing
    * last_update could be missing entirely
    * href could be missing entirely
    * href value could be empty

Possible returns:
    * (None, None)
    * (value, None)
    * (value, value)
*/
pub fn extract_timetable_link_and_last_update<'a>(html: &'a str, target_text: &str) -> (Option<&'a str>, Option<&'a str>) {
    let Some(text_pos) = html.find(target_text) else {
        return (None, None);
    };

    // ( No tag present on the page
    let Some(timetable_tag_start) = html[..text_pos].rfind('<') else {
        return (None, None);
    };
    let timetable_tag_start = timetable_tag_start + 1;
    let Some(timetable_tag_end) = html[text_pos..].find('>') else {
        return (None, None);
    };
    let timetable_tag_end = timetable_tag_end + text_pos + 1;
    // )

    // ( No href tag or no value yet
    let Some(href_value_start) = html[timetable_tag_start..text_pos].find("href=\"") else {
        return (None, None);
    };
    let href_value_start = href_value_start + timetable_tag_start + "href=\"".len();
    let Some(href_value_end) = html[href_value_start..text_pos].find('"') else {
        return (None, None);
    };
    let href_value_end = href_value_end + href_value_start;

    if href_value_start == href_value_end {
        return (None, None);
    }
    // )

    let href_value = &html[href_value_start..href_value_end];

    // (In 2020-2021, instead of <strong>last update</strong> the format was
    // "last update" directly or last update
    let starts_with_qm = html[timetable_tag_end..].starts_with('"');
    let starts_with_space = html[timetable_tag_end..].starts_with(' ') && !html[timetable_tag_end..].starts_with(" <");
    if starts_with_qm || starts_with_space {
        let last_update_start = timetable_tag_end + 1;

        let search_for = if starts_with_qm { '"' } else { '<' };
        let Some(last_update_end) = html[last_update_start..].find(search_for) else {
            return (Some(href_value), None)
        };
        let last_update_end = last_update_end + last_update_start;

        let last_update = &html[last_update_start..last_update_end];
        return (Some(href_value), Some(last_update));
    }
    // )

    // ( No mention of a last update on the page yet
    let Some(before_next_tag_start) = html[timetable_tag_end..].find('<') else {
        return (Some(href_value), None)
    };
    let before_next_tag_start = before_next_tag_start + timetable_tag_end + 1;

    // Instead of <strong ... > we hit </li>
    if html[before_next_tag_start..].starts_with('/') {
        return (Some(href_value), None);
    }

    let Some(next_tag_start) = html[before_next_tag_start..].find('>') else {
        return (Some(href_value), None)
    };
    let next_tag_start = next_tag_start + before_next_tag_start + 1;

    let Some(next_tag_end) = html[next_tag_start..].find("</") else {
        return (Some(href_value), None)
    };
    let next_tag_end = next_tag_end + next_tag_start;
    // )

    let last_update = &html[next_tag_start..next_tag_end];

    (Some(href_value), Some(last_update))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn fetch_or_cache_html(url: &str, cache_file: &str) -> String {
        let cache_dir = Path::new("test_cache");
        let file_path = cache_dir.join(cache_file);

        if let Ok(cached_html) = fs::read_to_string(&file_path) {
            return cached_html;
        }

        let response = reqwest::blocking::get(url).expect("GET request failed.");
        let html = response.text().expect("Cannot read response body.");

        if let Err(e) = fs::create_dir_all(cache_dir) {
            println!("Cannot create test_cache directory: {e}.");
        }
        if let Err(e) = fs::write(&file_path, &html) {
            println!("Cannot write response body to file: {e}.");
        }

        html
    }

    #[test]
    fn test_2020_11_12_archive_page() {
        let url = "https://web.archive.org/web/20201112031825/https://fmi.unibuc.ro/orar/";
        let html = fetch_or_cache_html(url, "fmi_orar_2020-11-12.html");

        assert_eq!(
            extract_timetable_link_and_last_update(&html, "Orarul grupe"),
            (
                Some("https://web.archive.org/web/20201112031825/https://drive.google.com/file/d/1-pp_jk5NFKMUQLgyy2vBZTmvnvA2hBkE/view?usp=sharing"),
                Some("(versiunea 6, actualizata 27.10)"),
            )
        );
    }

    #[test]
    fn test_2021_01_03_archive_page() {
        let url = "https://web.archive.org/web/20211203191939/https://fmi.unibuc.ro/orar/";
        let html = fetch_or_cache_html(url, "fmi_orar_2021-01-03.html");

        assert_eq!(
            extract_timetable_link_and_last_update(&html, "Orarul grupelor"),
            (
                Some("https://web.archive.org/web/20211203191939/https://bit.ly/3A2j31H"),
                Some("(actualizat 10.10)"),
            )
        );
    }

    #[test]
    fn test_2022_01_04_archive_page() {
        let url = "https://web.archive.org/web/20221204114711/https://fmi.unibuc.ro/orar/";
        let html = fetch_or_cache_html(url, "fmi_orar_2022-01-04.html");

        assert_eq!(
            extract_timetable_link_and_last_update(&html, "Orarul grupelor"),
            (
                Some("https://web.archive.org/web/20221204114711/http://bit.ly/3URn8S3"),
                None,
            )
        );
    }

    #[test]
    fn test_2023_08_21_archive_page() {
        let url = "https://web.archive.org/web/20230821170435/https://fmi.unibuc.ro/orar/";
        let html = fetch_or_cache_html(url, "fmi_orar_2023-08-2021.html");

        assert_eq!(
            extract_timetable_link_and_last_update(&html, "Orarul grupelor"),
            (
                Some("https://web.archive.org/web/20230821170435/http://bit.ly/419pbnJ"),
                None,
            )
        );
    }

    #[test]
    fn test_2024_11_09_archive_page() {
        let url = "https://web.archive.org/web/20241109002316/https://fmi.unibuc.ro/orar/";
        let html = fetch_or_cache_html(url, "fmi_orar_2024-11-09.html");

        assert_eq!(
            extract_timetable_link_and_last_update(&html, "Orarul grupelor"),
            (
                Some("https://web.archive.org/web/20241109002316/https://bit.ly/3N7HKTq"),
                Some("(actualizat 03.11.2024, ora 17:30)"),
            )
        );
    }

    #[test]
    fn test_2025_05_24_archive_page() {
        let url = "https://web.archive.org/web/20250524032301/https://fmi.unibuc.ro/orar/";
        let html = fetch_or_cache_html(url, "fmi_orar_2025-05-24.html");

        assert_eq!(
            extract_timetable_link_and_last_update(&html, "Orarul grupelor"),
            (
                Some("https://web.archive.org/web/20250524032301/https://bit.ly/41rUvjB"),
                Some("(actualizat 27.04.2025, ora 18:30)"),
            )
        );
    }
} 