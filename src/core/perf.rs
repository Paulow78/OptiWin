//! Mesures de performance et cache à durée de vie limitée.
//!
//! - `Perf` note les jalons du démarrage et la durée des commandes IPC : les plus lentes vont dans le
//!   journal, et le mode capture (`--screenshot`) les écrit dans `timings.txt` pour comparer avant/après.
//! - `Memo` garde le résultat d'une lecture coûteuse (PowerShell, parcours de disque) quelques secondes ou
//!   minutes. Deux appels simultanés pour la même clé n'en lancent qu'un : le second attend le premier.

use std::any::Any;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::core::common::Logger;

static START: OnceLock<Instant> = OnceLock::new();
static MARKS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Au-delà de ce seuil, une commande IPC est notée dans le journal.
const SLOW_IPC_MS: u128 = 250;

pub struct Perf;

impl Perf {
    /// À appeler tout au début de `main` : référence de tous les jalons.
    pub fn start() {
        let _ = START.get_or_init(Instant::now);
    }

    pub fn since_start_ms() -> u128 {
        START.get_or_init(Instant::now).elapsed().as_millis()
    }

    /// Jalon du démarrage (fenêtre créée, WebView prête, premier rendu…).
    pub fn mark(label: &str) {
        let line = format!("{:>6} ms  {}", Self::since_start_ms(), label);
        Logger::info(&format!("Démarrage : {}", line.trim_start()));
        Self::push(line);
    }

    /// Durée d'une commande IPC, mesurée côté Rust.
    pub fn ipc(cmd: &str, ms: u128) {
        if ms >= SLOW_IPC_MS {
            Logger::info(&format!("IPC lente : {} en {} ms", cmd, ms));
        }
        Self::push(format!("{:>6} ms  ipc {} ({} ms)", Self::since_start_ms(), cmd, ms));
    }

    fn push(line: String) {
        let mut g = MARKS.lock().unwrap_or_else(|e| e.into_inner());
        if g.len() < 2000 {
            g.push(line);
        }
    }

    pub fn report() -> String {
        let g = MARKS.lock().unwrap_or_else(|e| e.into_inner());
        let mut out = String::from("Temps depuis le lancement du processus, puis durée propre de chaque commande IPC.\n");
        for l in g.iter() {
            out.push_str(l);
            out.push('\n');
        }
        out
    }
}

type Shared = Arc<dyn Any + Send + Sync>;

#[derive(Default)]
struct Slot {
    value: Mutex<Option<(Instant, Shared)>>,
}

static SLOTS: LazyLock<Mutex<HashMap<&'static str, Arc<Slot>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub struct Memo;

impl Memo {
    fn slot(key: &'static str) -> Arc<Slot> {
        let mut g = SLOTS.lock().unwrap_or_else(|e| e.into_inner());
        g.entry(key).or_default().clone()
    }

    /// Valeur en cache si elle a moins de `ttl`, sinon recalculée par `f`.
    pub fn get<T, F>(key: &'static str, ttl: Duration, f: F) -> T
    where
        T: Clone + Send + Sync + 'static,
        F: FnOnce() -> T,
    {
        let slot = Self::slot(key);
        // Le verrou de la clé est tenu pendant le calcul : un appel concurrent attend au lieu de refaire le travail.
        let mut g = slot.value.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, v)) = g.as_ref() {
            if at.elapsed() <= ttl {
                if let Some(t) = v.downcast_ref::<T>() {
                    return t.clone();
                }
            }
        }
        let fresh = f();
        *g = Some((Instant::now(), Arc::new(fresh.clone()) as Shared));
        fresh
    }

    /// Valeur en cache encore valide, sans jamais calculer ni attendre un calcul en cours.
    pub fn peek<T>(key: &'static str, ttl: Duration) -> Option<T>
    where
        T: Clone + Send + Sync + 'static,
    {
        let slot = Self::slot(key);
        let g = slot.value.try_lock().ok()?;
        let (at, v) = g.as_ref()?;
        if at.elapsed() > ttl {
            return None;
        }
        v.downcast_ref::<T>().cloned()
    }

    pub fn invalidate(key: &'static str) {
        let slot = Self::slot(key);
        *slot.value.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn memo_keeps_value_until_ttl_or_invalidation() {
        let calls = AtomicUsize::new(0);
        let f = || {
            calls.fetch_add(1, Ordering::SeqCst);
            42u32
        };
        assert_eq!(Memo::get("test.memo.a", Duration::from_secs(60), f), 42);
        assert_eq!(Memo::get("test.memo.a", Duration::from_secs(60), f), 42);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        Memo::invalidate("test.memo.a");
        assert_eq!(Memo::get("test.memo.a", Duration::from_secs(60), f), 42);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(Memo::get("test.memo.a", Duration::ZERO, f), 42);
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn memo_peek_never_computes() {
        let key = "test.peek";
        assert_eq!(Memo::peek::<u32>(key, Duration::from_secs(60)), None);
        let _ = Memo::get(key, Duration::from_secs(60), || 7u32);
        assert_eq!(Memo::peek::<u32>(key, Duration::from_secs(60)), Some(7));
        assert_eq!(Memo::peek::<String>(key, Duration::from_secs(60)), None);
        Memo::invalidate(key);
        assert_eq!(Memo::peek::<u32>(key, Duration::from_secs(60)), None);
    }

    #[test]
    fn memo_concurrent_callers_compute_once() {
        let calls = Arc::new(AtomicUsize::new(0));
        let handles: Vec<_> = (0..6)
            .map(|_| {
                let c = calls.clone();
                std::thread::spawn(move || {
                    Memo::get("test.memo.b", Duration::from_secs(60), || {
                        c.fetch_add(1, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(60));
                        String::from("ok")
                    })
                })
            })
            .collect();
        for h in handles {
            assert_eq!(h.join().unwrap(), "ok");
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn memo_distinguishes_keys_and_types() {
        assert_eq!(Memo::get("test.memo.c", Duration::from_secs(60), || 1i64), 1);
        assert_eq!(Memo::get("test.memo.d", Duration::from_secs(60), || vec![1u8, 2]), vec![1u8, 2]);
        // Même clé lue avec un autre type : recalcul plutôt qu'une valeur incohérente.
        assert_eq!(Memo::get("test.memo.c", Duration::from_secs(60), || "x".to_string()), "x");
    }
}
