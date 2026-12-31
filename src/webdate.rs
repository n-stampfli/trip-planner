//! formatdate(usegmt=True), the Date header.
use crate::py;

pub fn format(seconds: i64) -> String {
    let day = seconds.div_euclid(86400);
    let second = seconds.rem_euclid(86400);
    let (y, m, d) = py::civil_from_days(day);
    let weekday = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][day.rem_euclid(7) as usize];
    let month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov",
        "Dec"][(m - 1) as usize];
    format!("{weekday}, {d:02} {month} {y:04} {:02}:{:02}:{:02} GMT", second / 3600, second / 60 % 60, second % 60)
}
