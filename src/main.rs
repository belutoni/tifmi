mod timetable;

use timetable::extract_timetable_link_and_last_update;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let url = "https://fmi.unibuc.ro/orar/";

    let response = reqwest::blocking::get(url)?;
    let html = response.text()?;

    let (a, b) = extract_timetable_link_and_last_update(&html, "Orarul grupelor");
    let a = a.unwrap();
    let b = b.unwrap();
    println!("{a}\n{b}");

    let response = reqwest::blocking::get(a)?;
    let final_url = response.url().as_str();
    println!("{final_url}");

    Ok(())
}