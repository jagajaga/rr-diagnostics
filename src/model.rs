//! In-memory model only. No actuation service IDs or physical addresses.
use std::sync::{Arc, Mutex};

#[derive(Clone, uniffi::Record)]
pub struct Module {
    pub name: String,
    pub bus: String,
    pub codes: Vec<String>,
    pub detail: String,
}
#[derive(Clone, uniffi::Record)]
pub struct Snapshot {
    pub modules: Vec<Module>,
    pub corners: Vec<i32>,
    pub values: Vec<f64>,
    pub history: Vec<String>,
    pub service: u32,
    pub lights: bool,
    pub pump: u32,
}
struct State {
    tick: u32,
    s: Snapshot,
}
#[derive(uniffi::Object)]
pub struct Simulator(Mutex<State>);

#[uniffi::export]
impl Simulator {
    #[uniffi::constructor]
    pub fn new(engine: String, year: u16) -> Arc<Self> {
        let diesel = engine == "3.6 TDV8";
        let modules = [
            (
                engine.as_str(),
                if diesel { "P132B-22" } else { "" },
                if diesel {
                    "Boost control A · simulated high signal"
                } else {
                    "Simulated idle"
                },
            ),
            (
                "Air suspension",
                "C1A20-64",
                "Ride level · simulated slow pressure rise",
            ),
            ("ABS and stability", "", "Four wheel speeds 0 km/h"),
            ("Transmission", "", "Park · input shaft 0 rpm"),
            ("Transfer case", "", "High range · stationary"),
            ("Body gateway", "", "Doors closed · lamps off"),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (name, code, detail))| Module {
            name: name.into(),
            bus: if year < 2007 {
                "Model only"
            } else if i == 5 {
                "MS-CAN"
            } else {
                "HS-CAN"
            }
            .into(),
            codes: if code.is_empty() {
                vec![]
            } else {
                vec![code.into()]
            },
            detail: detail.into(),
        })
        .collect();
        Arc::new(Self(Mutex::new(State {
            tick: 0,
            s: Snapshot {
                modules,
                corners: vec![-4, 3, -2, 5],
                values: vec![760., 86., 101., 13.9, 9.5],
                history: vec!["Simulator initialized · no vehicle connection".into()],
                service: 180,
                lights: false,
                pump: 0,
            },
        })))
    }

    pub fn snapshot(&self) -> Snapshot {
        self.0.lock().unwrap().s.clone()
    }
    pub fn step(&self) -> Vec<f64> {
        let mut st = self.0.lock().unwrap();
        st.tick = st.tick.wrapping_add(1);
        let t = f64::from(st.tick);
        let s = &mut st.s;
        s.values[0] = 760. + 18. * (t / 4.).sin() + 6. * (t * 1.7).cos();
        s.values[1] = 86. + 2. * (t / 30.).sin();
        s.values[2] = 101. + 1.8 * (t / 7.).sin();
        s.values[3] = 13.9 + 0.12 * (t / 6.).cos();
        if s.pump > 0 {
            s.values[4] = (s.values[4] + 0.12).min(12.);
            s.pump -= 1;
            if s.pump == 0 {
                s.history.push("Compressor simulation ended".into())
            }
        }
        s.values.clone()
    }

    pub fn apply(&self, action: String, index: u32, offsets: Vec<i32>, confirmed: bool) -> bool {
        if !confirmed {
            return false;
        }
        let mut st = self.0.lock().unwrap();
        let s = &mut st.s;
        let note = match action.as_str() {
            "clear" => {
                let Some(m) = s.modules.get_mut(index as usize) else {
                    return false;
                };
                if m.codes.is_empty() {
                    return false;
                }
                let note = format!("Cleared {} · {}", m.name, m.codes.join(", "));
                m.codes.clear();
                m.detail = "Memory cleared · underlying condition unknown".into();
                note
            }
            "calibrate"
                if s.pump == 0
                    && offsets.len() == 4
                    && offsets.iter().all(|v| (-20..=20).contains(v)) =>
            {
                s.corners = offsets;
                format!("Ride level offsets set to {:?} mm", s.corners)
            }
            "pump" if s.pump == 0 => {
                s.pump = 10;
                "Compressor on for ten samples".to_string()
            }
            "service" => {
                s.service = 0;
                "Service counter reset to zero".into()
            }
            "lights" => {
                s.lights = !s.lights;
                s.modules[5].detail = format!(
                    "Doors closed · courtesy lights {}",
                    if s.lights { "on" } else { "off" }
                );
                s.modules[5].detail.clone()
            }
            _ => return false,
        };
        s.history.push(note);
        true
    }
}
