//! Cuándo se grabó cada replay. Las fechas son milisegundos en la hora de aquí, sin zona horaria.

use idiomas::t;

const DAY: i64 = 24 * 60 * 60 * 1000;
const MONTHS: [&str; 12] = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];
/// El 1 de enero de 1970 fue jueves.
const WEEK: [&str; 7] = ["Jueves", "Viernes", "Sábado", "Domingo", "Lunes", "Martes", "Miércoles"];

/// Días desde 1970 de una fecha del calendario. Los años empiezan en marzo, para que el día de más quede al final.
fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    year * 365 + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + of_year - 719_468
}

fn calendar(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    (year + era * 400 + i64::from(month <= 2), month, day)
}

/// `None` si esa fecha no existe.
pub fn at(year: i64, month: i64, day: i64, hour: i64, minute: i64) -> Option<i64> {
    let whole = days(year, month, day);
    let real = (1..=12).contains(&month) && calendar(whole) == (year, month, day);
    (real && (0..24).contains(&hour) && (0..60).contains(&minute))
        .then_some(whole * DAY + (hour * 60 + minute) * 60_000)
}

/// La fecha que lleva el nombre, como `HBReplay-2024-01-31-20h05m`, y lo que va detrás.
pub fn from_name(name: &str) -> Option<(i64, &str)> {
    const SHAPE: &[u8] = b"dddd-dd-dd dd.dd.";
    let bytes = name.as_bytes();
    (0..(bytes.len() + 1).saturating_sub(SHAPE.len())).find_map(|start| {
        let found = &bytes[start..start + SHAPE.len()];
        let fits = found.iter().zip(SHAPE).enumerate().all(|(i, (byte, shape))| match (i, shape) {
            (_, b'd') => byte.is_ascii_digit(),
            (10, _) => matches!(byte, b' ' | b'-'),
            (13, _) => *byte == b'h',
            (16, _) => *byte == b'm',
            _ => byte == shape,
        });
        let number = |from: usize, to: usize| found[from..to].iter().fold(0, |n, b| n * 10 + i64::from(b - b'0'));
        let date = fits.then(|| at(number(0, 4), number(5, 7), number(8, 10), number(11, 13), number(14, 16)));
        Some((date??, &name[start + SHAPE.len()..]))
    })
}

/// Como se dice: hoy, ayer, el día de la semana o la fecha.
pub fn spoken(date: i64, now: i64) -> String {
    let (day, today) = (date.div_euclid(DAY), now.div_euclid(DAY));
    match today - day {
        0 => t("Hoy").into(),
        1 => t("Ayer").into(),
        2..=6 => t(WEEK[day.rem_euclid(7) as usize]).into(),
        _ => {
            let (year, month, day) = calendar(day);
            let month = t(MONTHS[month as usize - 1]);
            if year == calendar(today).0 { format!("{day} {month}") } else { format!("{day} {month} {year}") }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_calendario_va_y_vuelve() {
        assert_eq!((days(1970, 1, 1), days(2000, 3, 1), days(2026, 12, 27)), (0, 11_017, 20_814));
        for day in (-800_000..800_000).step_by(97) {
            let (y, m, d) = calendar(day);
            assert_eq!(days(y, m, d), day);
        }
        assert_eq!(at(2025, 2, 29, 0, 0), None);
        assert!(at(2024, 2, 29, 23, 59).is_some());
        assert_eq!((at(2024, 13, 1, 0, 0), at(2024, 1, 1, 24, 0), at(2024, 0, 1, 0, 0)), (None, None, None));
    }

    #[test]
    fn la_fecha_sale_del_nombre() {
        let date = at(2024, 1, 31, 20, 5).unwrap();
        assert_eq!(from_name("HBReplay-2024-01-31-20h05m"), Some((date, "")));
        assert_eq!(from_name("2024-01-31 20h05m33 Sala ñ"), Some((date, "33 Sala ñ")));
        assert_eq!(from_name("ñ1-2024-01-31-20h05m-copia").unwrap().1, "-copia");
        for odd in ["", "final", "2024-02-31-20h05m", "2024-01-31T20-05-33", "2024-01-31-20h05"] {
            assert_eq!(from_name(odd), None, "{odd}");
        }
    }

    #[test]
    fn las_fechas_se_dicen_como_se_habla() {
        let now = at(2026, 12, 27, 0, 30).unwrap();
        let say = |month, day, year| spoken(at(year, month, day, 23, 0).unwrap(), now);
        assert_eq!((say(12, 27, 2026), say(12, 26, 2026)), ("Hoy".into(), "Ayer".into()));
        assert_eq!((say(12, 25, 2026), say(12, 21, 2026)), ("Viernes".into(), "Lunes".into()));
        assert_eq!((say(12, 20, 2026), say(3, 3, 2024)), ("20 dic".into(), "3 mar 2024".into()));
        // Un reloj mal puesto da fechas que aún no han llegado.
        assert_eq!(say(1, 2, 2027), "2 ene 2027");
    }
}
