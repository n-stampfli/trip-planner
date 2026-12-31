pub const STATIONS: &[&str] = &["Luzern", "Zürich HB", "Winterthur", "Bern", "Basel SBB", "St. Gallen",
"Olten", "Zug", "Aarau", "Chur", "Thun", "Biel/Bienne",
"Schaffhausen", "Baden", "Lugano", "Zürich Oerlikon"];
pub const LINES: &[&str] = &["IC 1", "IC 2", "IR 36", "S 3", "IC 8", "RE 4"];
pub fn direct(a: &str, b: &str) -> Option<i64> {
    match (a, b) {
        ("Luzern", "Zürich HB") | ("Zürich HB", "Luzern") => Some(45),
        ("Zürich HB", "Winterthur") | ("Winterthur", "Zürich HB") => Some(20),
        ("Luzern", "Zug") | ("Zug", "Luzern") => Some(25),
        ("Zürich HB", "Zug") | ("Zug", "Zürich HB") => Some(25),
        ("Zürich HB", "Bern") | ("Bern", "Zürich HB") => Some(56),
        ("Zürich HB", "Basel SBB") | ("Basel SBB", "Zürich HB") => Some(53),
        ("Zürich HB", "Olten") | ("Olten", "Zürich HB") => Some(30),
        ("Olten", "Bern") | ("Bern", "Olten") => Some(27),
        ("Olten", "Basel SBB") | ("Basel SBB", "Olten") => Some(21),
        ("Olten", "Luzern") | ("Luzern", "Olten") => Some(38),
        ("Winterthur", "St. Gallen") | ("St. Gallen", "Winterthur") => Some(37),
        ("Zürich HB", "Aarau") | ("Aarau", "Zürich HB") => Some(24),
        ("Zürich HB", "Chur") | ("Chur", "Zürich HB") => Some(75),
        ("Bern", "Thun") | ("Thun", "Bern") => Some(20),
        ("Bern", "Biel/Bienne") | ("Biel/Bienne", "Bern") => Some(25),
        ("Winterthur", "Schaffhausen") | ("Schaffhausen", "Winterthur") => Some(30),
        ("Zürich HB", "Baden") | ("Baden", "Zürich HB") => Some(15),
        ("Zürich HB", "Zürich Oerlikon") | ("Zürich Oerlikon", "Zürich HB") => Some(7),
        ("Luzern", "Lugano") | ("Lugano", "Luzern") => Some(105),
        ("Winterthur", "Luzern") | ("Luzern", "Winterthur") => Some(62),
        _ => None,
    }
}
