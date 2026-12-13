mod timetable;
mod ddrive;

use std::path::Path;

use timetable::*;
use ddrive::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let url = "https://fmi.unibuc.ro/orar/";

    let response = reqwest::blocking::get(url)?;
    let html = response.text()?;

    let (a, b) = extract_timetable_link_and_last_update(&html, "Orarul grupelor");
    let a = a.unwrap();
    let b = b.unwrap();
    println!("{a}\n{b}");

    let client = reqwest::blocking::Client::builder()
        .user_agent("Mozilla/5.0")
        .build()?;

    let response = client.head(a).send()?;
    let final_url = response.url().as_str();

    
    download_drive_pages(&client, final_url, PageTarget::Page(43), 2500, Path::new("output_pages"))?;
    
    println!("{final_url}");

    Ok(())
}