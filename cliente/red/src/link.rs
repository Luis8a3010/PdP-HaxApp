//! Cómo ha ido la conexión en el último minuto: cuánto tarda, qué se pierde y cuándo se corta.

use std::collections::VecDeque;

/// Milisegundos que se recuerdan.
pub const WINDOW: f64 = 60_000.0;
/// Sin respuesta en este tiempo, el paquete se da por perdido.
const LOST_AFTER: f64 = 2_000.0;
/// Un paquete suelto que se pierde para la partida unos 300 ms y no se nota: eso no es un corte.
const CUT: f64 = 400.0;
/// Se mide una vez por segundo: de sobra para un minuto.
const MAX_KEPT: usize = 200;

#[derive(Default)]
pub(crate) struct Link {
    /// Cuándo salió cada medida y cuánto tardó la respuesta.
    probes: VecDeque<(f64, Option<f64>)>,
    /// Principio y fin.
    cuts: VecDeque<(f64, f64)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Probe {
    Answered(f64),
    Lost,
}

/// Todo en milisegundos, contando hacia atrás desde ahora.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Monitor {
    /// De la más antigua a la más reciente.
    pub probes: Vec<(f64, Probe)>,
    /// Cuánto hace que empezó y que acabó cada corte.
    pub cuts: Vec<(f64, f64)>,
}

impl Link {
    pub fn sent(&mut self, now: f64) {
        keep(&mut self.probes, (now, None));
    }

    /// `sent` lo devuelve el anfitrión: puede ser cualquier cosa.
    pub fn answered(&mut self, sent: f64, now: f64) {
        if let Some((_, delay @ None)) = self.probes.iter_mut().find(|(at, _)| *at == sent) {
            *delay = Some(now - sent);
        }
    }

    /// La partida no avanzó entre estos dos momentos.
    pub fn advanced(&mut self, before: f64, now: f64) {
        if now - before > CUT {
            keep(&mut self.cuts, (before, now));
        }
    }

    /// `advanced` es la última vez que avanzó la partida: puede estar cortada ahora mismo.
    pub fn monitor(&self, now: f64, advanced: Option<f64>) -> Monitor {
        let probes = self.probes.iter().filter_map(|&(sent, delay)| {
            let ago = now - sent;
            let probe = match delay {
                Some(delay) => Probe::Answered(delay),
                None if ago > LOST_AFTER => Probe::Lost,
                None => return None,
            };
            (ago <= WINDOW).then_some((ago, probe))
        });
        let current = advanced.filter(|at| now - at > CUT).map(|at| (at, now));
        let cuts = self.cuts.iter().copied().chain(current).filter(|(_, end)| now - end <= WINDOW);
        Monitor {
            probes: probes.collect(),
            cuts: cuts.map(|(start, end)| ((now - start).min(WINDOW), now - end)).collect(),
        }
    }
}

fn keep<T>(all: &mut VecDeque<T>, new: T) {
    if all.len() >= MAX_KEPT {
        all.pop_front();
    }
    all.push_back(new);
}

impl Monitor {
    /// Parte de los paquetes que no volvieron, de 0 a 1.
    pub fn lost(&self) -> Option<f64> {
        let lost = self.probes.iter().filter(|(_, probe)| *probe == Probe::Lost).count();
        (!self.probes.is_empty()).then(|| lost as f64 / self.probes.len() as f64)
    }

    /// El ping más alto.
    pub fn worst(&self) -> Option<f64> {
        let delays = self.probes.iter().filter_map(|(_, probe)| match probe {
            Probe::Answered(delay) => Some(*delay),
            Probe::Lost => None,
        });
        delays.reduce(f64::max)
    }

    /// Milisegundos que la partida ha estado cortada.
    pub fn cut_time(&self) -> f64 {
        self.cuts.iter().fold(0.0, |sum, (start, end)| sum + start - end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn una_medida_sin_respuesta_se_da_por_perdida() {
        let mut link = Link::default();
        for sent in [0.0, 1000.0, 2000.0, 3000.0] {
            link.sent(sent);
        }
        link.answered(0.0, 40.0);
        link.answered(2000.0, 2060.0);
        // La última todavía puede llegar.
        let monitor = link.monitor(3500.0, None);
        let expected = [(3500.0, Probe::Answered(40.0)), (2500.0, Probe::Lost), (1500.0, Probe::Answered(60.0))];
        assert_eq!(monitor.probes, expected);
        assert_eq!((monitor.lost(), monitor.worst()), (Some(1.0 / 3.0), Some(60.0)));
        // Si al final llega, no se había perdido.
        link.answered(1000.0, 3600.0);
        assert_eq!(link.monitor(3600.0, None).lost(), Some(0.0));
    }

    #[test]
    fn solo_cuentan_las_respuestas_a_lo_que_se_mando() {
        let mut link = Link::default();
        link.sent(1000.0);
        link.answered(1.0, 1100.0);
        link.answered(f64::NAN, 1100.0);
        link.answered(1000.0, 1050.0);
        link.answered(1000.0, 9000.0);
        assert_eq!(link.monitor(1100.0, None).probes, [(100.0, Probe::Answered(50.0))]);
    }

    #[test]
    fn un_corte_se_ve_tambien_mientras_dura() {
        let mut link = Link::default();
        link.advanced(1000.0, 1300.0);
        link.advanced(1300.0, 2100.0);
        assert_eq!(link.monitor(2200.0, Some(2100.0)).cuts, [(900.0, 100.0)]);
        let monitor = link.monitor(3100.0, Some(2100.0));
        assert_eq!(monitor.cuts, [(1800.0, 1000.0), (1000.0, 0.0)]);
        assert_eq!(monitor.cut_time(), 1800.0);
    }

    #[test]
    fn solo_recuerda_el_ultimo_minuto() {
        let mut link = Link::default();
        for i in 0..500 {
            let now = f64::from(i) * 1000.0;
            link.sent(now);
            link.answered(now, now + 30.0);
            link.advanced(now, now + 900.0);
        }
        let monitor = link.monitor(500_000.0, None);
        assert_eq!((monitor.probes.len(), monitor.cuts.len()), (60, 60));
        assert!(monitor.probes.iter().all(|(ago, _)| *ago <= WINDOW));
        // Un corte que empezó antes solo cuenta desde donde se ve.
        link.advanced(400_000.0, 499_000.0);
        assert_eq!(link.monitor(500_000.0, None).cuts.last(), Some(&(WINDOW, 1000.0)));
        assert!(link.probes.len() <= MAX_KEPT && link.cuts.len() <= MAX_KEPT);
        assert_eq!(Link::default().monitor(0.0, None).lost(), None);
    }
}
