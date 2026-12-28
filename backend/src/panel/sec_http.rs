// Cliente HTTP de la SEC: ritmo máximo común a todas las tareas y reintentos con espera creciente. La SEC permite 10 solicitudes por segundo
// por IP y exige identificarse; un bloqueo cuesta más que la velocidad ganada.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::future::Future;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use serde::de::DeserializeOwned;
use tokio::sync::Mutex;
use tokio::time::Instant;

/// Tope de lo que se lee de una respuesta; los companyfacts más grandes pesan decenas de MB.
const MAX_CUERPO: usize = 256 << 20;

pub struct ClienteSec {
    http: reqwest::Client,
    intervalo: Duration,
    reintentos: i64,
    espera: Duration,
    siguiente: Mutex<Instant>,
}

impl ClienteSec {
    pub fn new(user_agent: &str, timeout: Duration, intervalo: Duration, reintentos: i64, espera: Duration) -> Result<Self> {
        let http = reqwest::Client::builder().timeout(timeout).user_agent(user_agent).build()?;
        Ok(ClienteSec { http, intervalo, reintentos, espera, siguiente: Mutex::new(Instant::now()) })
    }

    /// Reserva el próximo hueco del ritmo común y duerme hasta él.
    async fn esperar_turno(&self) {
        if self.intervalo.is_zero() {
            return;
        }
        let turno = {
            let mut sig = self.siguiente.lock().await;
            let turno = (*sig).max(Instant::now());
            *sig = turno + self.intervalo;
            turno
        };
        tokio::time::sleep_until(turno).await;
    }

    /// Ejecuta `f` hasta `reintentos` veces; cada intento respeta el ritmo y, si falla, espera más que el anterior.
    async fn reintentar<T, F, Fut>(&self, contexto: &str, mut f: F) -> Result<T>
    where
        F: FnMut() -> Fut,
        Fut: Future<Output = Result<T>>,
    {
        let mut ultimo = anyhow!("sin intentos");
        for intento in 1..=self.reintentos.max(1) {
            self.esperar_turno().await;
            match f().await {
                Ok(v) => return Ok(v),
                Err(e) => {
                    log::debug!("Panel: {contexto}: intento {intento}/{} falló: {e}", self.reintentos);
                    ultimo = e;
                }
            }
            tokio::time::sleep(self.espera * intento as u32).await;
        }
        Err(ultimo)
    }

    async fn cuerpo(&self, url: &str) -> Result<Vec<u8>> {
        let resp = self.http.get(url).send().await?;
        if !resp.status().is_success() {
            bail!("HTTP {} en {url}", resp.status().as_u16());
        }
        let b = resp.bytes().await?;
        if b.len() > MAX_CUERPO {
            bail!("la respuesta supera {} MB", MAX_CUERPO >> 20);
        }
        Ok(b.to_vec())
    }

    /// Baja una URL y la decodifica como JSON.
    pub async fn json<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        self.reintentar(url, || async { Ok(serde_json::from_slice(&self.cuerpo(url).await?)?) }).await
    }

    /// Baja una URL como texto.
    pub async fn texto(&self, url: &str) -> Result<String> {
        self.reintentar(url, || async { Ok(String::from_utf8_lossy(&self.cuerpo(url).await?).into_owned()) }).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test(start_paused = true)]
    async fn retries_with_growing_waits_and_gives_the_last_error() {
        let c = ClienteSec::new("t", Duration::from_secs(1), Duration::ZERO, 3, Duration::from_millis(100)).unwrap();
        let n = AtomicUsize::new(0);
        let t0 = Instant::now();
        let r: Result<()> = c
            .reintentar("x", || async {
                n.fetch_add(1, Ordering::SeqCst);
                bail!("falla {}", n.load(Ordering::SeqCst))
            })
            .await;
        assert_eq!(r.unwrap_err().to_string(), "falla 3");
        assert_eq!(n.load(Ordering::SeqCst), 3);
        assert_eq!(t0.elapsed(), Duration::from_millis(100 + 200 + 300));
    }

    #[tokio::test(start_paused = true)]
    async fn succeeds_on_the_second_attempt_and_paces_requests() {
        let c = ClienteSec::new("t", Duration::from_secs(1), Duration::from_millis(125), 3, Duration::from_millis(10)).unwrap();
        let n = AtomicUsize::new(0);
        let v = c.reintentar("x", || async { if n.fetch_add(1, Ordering::SeqCst) == 0 { bail!("una vez") } else { Ok(7) } }).await.unwrap();
        assert_eq!(v, 7);
        let t0 = Instant::now();
        for _ in 0..4 {
            c.esperar_turno().await;
        }
        assert!(t0.elapsed() >= Duration::from_millis(125 * 3));
    }
}
