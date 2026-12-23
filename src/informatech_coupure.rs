//! InformaTech C1 P4: « Couper l'accès » started from the engine's own stop window (Scylla's ruling
//! notes/20261223-c1-p4-couper-acces-decision.md, option A; Sanji's proposal Arka
//! notes/20261223-c1-p4-couper-acces-proposition.md). The window shows when the stop of the standing agreement could
//! not be written on this PC; its button asks this service to cut the access, with no Hub and no Windows prompt.
//!
//! What a cut is, in the ruling's order (condition 2). The PC never waits on the server:
//! - (a) a password nobody knows, drawn by the function of `--password-random`, in force in this service AND on disk;
//! - every other way in goes too (condition 5): the one-time password, the standing agreement, and the access
//!   itself: this PC forgets its token, so nothing is rotated or posted for it and every login is refused (I1);
//! - (b) every incoming connection is closed, (c) and closed again if one came back in between (S-087);
//! - the window gets its answer here: `coupe` or `non-coupe`, from what is true on this PC only (conditions 3, 8);
//! - (d) the cut is kept (its own file, memory if the disk refuses) and published for the Hub (condition 9);
//! - (e) `POST /v1/acces/retirer { jeton }`, sent again every 5 minutes and at each start until a 2xx or a 410, and
//!   dropped for good as soon as a new opening replaces that access (condition 6).
//!
//! Lower-only by construction (condition 1): the request carries no field; the password, the address and the token
//! are this service's own. A cut and a stop run one at a time (condition 7).
//!
//! The pure parts are compiled and tested on any host; everything that touches Windows is in `service`.

#![cfg_attr(not(windows), allow(dead_code))]

use crate::informatech_acces::empreinte;
use serde_derive::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};

/// How many times « Couper l'accès » marked the connections since this process started. A connection keeps the
/// count it read right before its password was checked (connection.rs `informatech_mot_de_passe`); once the count
/// has moved, that connection is closed by its own loop within a second, a login still on its way is refused at the
/// door, and a click on its request window is refused: whatever stage it was at.
static COUPES: AtomicU64 = AtomicU64::new(0);

pub(crate) fn coupes() -> u64 {
    COUPES.load(Ordering::SeqCst)
}

fn marquer() {
    COUPES.fetch_add(1, Ordering::SeqCst);
}

/// What the stop window says after « Couper l'accès » (Styx, Leia revues/20261220-c1-textes-client.md, « 21/12, for
/// Sanji » 1). `pub`: it travels in `ipc::Data`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoupeFaite {
    /// The PC step is done and holds across a restart. Says nothing of the server (condition 8).
    Coupe,
    /// « L'accès n'a pas pu être coupé. Appelez InformaTech au {tel}. »
    NonCoupe,
}

impl CoupeFaite {
    /// The word the client app gets (`main_get_common`, key `informatech-couper-acces`). The window reads anything
    /// else, an empty answer included, as `non-coupe`: it never says « coupé » on a doubt.
    pub(crate) fn mot(self) -> &'static str {
        match self {
            CoupeFaite::Coupe => "coupe",
            CoupeFaite::NonCoupe => "non-coupe",
        }
    }
}

/// Conditions 3, 5 and 8: « coupé » only when the three are true on this PC. `mot_de_passe`: the new password is in
/// force and on disk. `personne`: no connection, request window or login is left. `oublie`: this service holds no
/// access any more, so no restart can rotate a password and post it for the access that was cut. The server's answer
/// and the cut's own file are never part of it (conditions 2, 4).
pub(crate) fn coupe_faite(mot_de_passe: bool, personne: bool, oublie: bool) -> CoupeFaite {
    if mot_de_passe && personne && oublie {
        CoupeFaite::Coupe
    } else {
        CoupeFaite::NonCoupe
    }
}

/// A local permanent password as the engine keeps it: (storage, salt). Never a plain password.
pub(crate) type Stockage = (String, String);

/// Condition 3: what the engine's config file holds, from its text (TOML). None = it does not read.
pub(crate) fn mot_de_passe_sur_disque(toml: &str) -> Option<Stockage> {
    let v = toml.parse::<hbb_common::toml::Value>().ok()?;
    let champ = |nom: &str| v.get(nom).and_then(|c| c.as_str()).unwrap_or("").to_owned();
    Some((champ("password"), champ("salt")))
}

/// Condition 3: the new password counts only if the service took it (`applique`), the storage in memory is a new one,
/// and the file read back after the change holds a storage that is not the one it held before. A file that does not
/// read after the change, or that still holds the old storage, means memory only: the old password would be back
/// after a restart, so this is « not cut ». Before/after on each side: memory and disk need not spell a storage alike.
pub(crate) fn mot_de_passe_persiste(
    applique: bool,
    memoire_avant: &Stockage,
    memoire_apres: &Stockage,
    disque_avant: Option<&Stockage>,
    disque_apres: Option<&Stockage>,
) -> bool {
    let en_memoire = applique && !memoire_apres.0.is_empty() && memoire_apres.0 != memoire_avant.0;
    let sur_disque = disque_apres.is_some_and(|apres| !apres.0.is_empty() && disque_avant.map_or(true, |avant| avant.0 != apres.0));
    en_memoire && sur_disque
}

/// Condition 10: one reference per cut, 16 lower-case hex digits from the OS generator. The server takes exactly that
/// shape as a per-machine dedupe key and answers 400 to a whole opening for anything else (condition 13).
pub(crate) fn nouvelle_reference() -> String {
    use hbb_common::rand::{rngs::OsRng, RngCore};
    let mut b = [0u8; 8];
    OsRng.fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub(crate) fn reference_valide(r: &str) -> bool {
    r.len() == 16 && r.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The cut as it is published and kept: its reference, the PC's clock at the cut (seconds since 1970 UTC, for the
/// display only, never to date it), and the SHA-256 of the token of the access that was cut. Never the token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Coupure {
    pub reference: String,
    pub t: u64,
    pub empreinte: String,
}

/// A cut the server has not had yet, with what the retry needs: the address and the token of THAT access (condition
/// 6), since the cut makes the engine forget them. Kept in the service's admin-only folder, where the token already
/// was (`informatech-rotation.json`). No `Debug` outside tests: it would print the token.
#[cfg_attr(test, derive(Debug))]
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EnAttente {
    pub coupure: Coupure,
    pub url: String,
    pub jeton: String,
}

/// The file is a few hundred bytes; anything bigger is not ours.
pub(crate) const MAX_FICHIER: usize = 2048;

pub(crate) fn octets_en_attente(a: &EnAttente) -> Vec<u8> {
    serde_json::to_vec(a).unwrap_or_default()
}

/// The waiting cut in the file's bytes. None = not one we read: too big, not our shape, a reference that is not 16
/// lower-case hex, an address that is not https, no token, or a fingerprint that is not this token's. Such a file
/// starts nothing: no request is ever built from it.
pub(crate) fn lire_en_attente(octets: &[u8]) -> Option<EnAttente> {
    if octets.len() > MAX_FICHIER {
        return None;
    }
    let a = serde_json::from_slice::<EnAttente>(octets).ok()?;
    let ok = reference_valide(&a.coupure.reference)
        && a.url.starts_with("https://")
        && !a.jeton.is_empty()
        && a.coupure.empreinte == empreinte(&a.jeton);
    ok.then_some(a)
}

/// Condition 6: the engine holds the token of another access now: a new opening replaced the one that was cut.
pub(crate) fn coupure_remplacee(c: &Coupure, jeton: &str) -> bool {
    c.empreinte != empreinte(jeton)
}

/// `POST /v1/acces/retirer { jeton }`: no `motif`, the client's own cut (Franky 23/12), with the token of the access
/// that was cut and nothing else.
pub(crate) fn corps_retirer(jeton: &str) -> serde_json::Value {
    serde_json::json!({ "jeton": jeton })
}

/// Condition 6: the retry stops for good on a 2xx or a 410 (already withdrawn). Anything else, no answer included,
/// leaves it waiting.
pub(crate) fn retrait_fini(statut: Option<u16>) -> bool {
    matches!(statut, Some(200..=299) | Some(410))
}

/// What one turn of the service's clock does with a waiting cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tour {
    Rien,
    /// A new opening replaced the access: the cut is dropped, never sent again, its publication removed.
    Abandonner,
    Envoyer,
}

/// Condition 6. `jeton_present`: the token the engine holds now, if any (none after a cut that went through). A new
/// opening wins over everything; otherwise sent at once (a start, or never sent), then every 5 minutes, and at once
/// when the clock moved back: the stop's own pace.
pub(crate) fn tour_decide(c: &Coupure, jeton_present: Option<&str>, dernier_envoi: Option<u64>, maintenant: u64) -> Tour {
    if jeton_present.is_some_and(|j| coupure_remplacee(c, j)) {
        return Tour::Abandonner;
    }
    if crate::informatech_acces::relancer_arret(dernier_envoi, maintenant) {
        Tour::Envoyer
    } else {
        Tour::Rien
    }
}

/// Condition 9: a published cut names its access (`coupureAcces`). It is removed once the engine holds the token of
/// another access; with no token, or the same one, it stays, so the Hub can still say who cut.
pub(crate) fn publication_perimee(acces_publie: Option<&str>, jeton_present: Option<&str>) -> bool {
    matches!((acces_publie, jeton_present), (Some(a), Some(j)) if a != empreinte(j))
}

/// Condition 9: the cut in `HKLM\SOFTWARE\InformaTech\OPMD-sans-clic`, beside the stop's `etat` and `t`, which are
/// left as they are. `coupure`: the reference (the Hub's `enAttenteRef`). `coupureAcces`: the SHA-256 of the token of
/// the access that was cut, so a Hub says « coupé » for that access only (it holds the token and compares).
/// `coupureT`: the PC's clock at the cut (REG_QWORD). `coupureEtat`: `en-attente` until the server has it, then
/// `livree` (the Hub sends `enAttente` only for the first).
pub(crate) const VALEUR_REFERENCE: &str = "coupure";
pub(crate) const VALEUR_ACCES: &str = "coupureAcces";
pub(crate) const VALEUR_T: &str = "coupureT";
pub(crate) const VALEUR_ETAT: &str = "coupureEtat";
pub(crate) const ETAT_EN_ATTENTE: &str = "en-attente";
pub(crate) const ETAT_LIVREE: &str = "livree";

#[cfg(windows)]
pub(crate) mod service {
    use super::*;
    use crate::informatech_acces::service::maintenant_s;
    use std::time::{Duration, Instant};

    const FICHIER: &str = "informatech-coupure.json";
    const TEMPORAIRE: &str = "informatech-coupure.tmp";
    /// (b), (c): how long each close waits for the connections' own loops (they look every second).
    const ATTENTE_FERMETURE: Duration = Duration::from_secs(4);
    const PAS_FERMETURE: Duration = Duration::from_millis(100);

    /// Condition 7: one at a time, a cut or a stop. Also taken by the rotation around its own writes
    /// (`si_pas_coupe`), so a rotation step in flight can never put back what a cut just removed.
    static SERIE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn serie() -> std::sync::MutexGuard<'static, ()> {
        SERIE.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Condition 7: how many cuts ended since this process started, and what the last one answered.
    static FAITES: std::sync::Mutex<(u64, CoupeFaite)> = std::sync::Mutex::new((0, CoupeFaite::NonCoupe));

    fn faites() -> std::sync::MutexGuard<'static, (u64, CoupeFaite)> {
        FAITES.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Condition 4: the waiting cut, in memory first: the disk that refused the stop may refuse the cut, and the
    /// server step is still retried while this service runs.
    static MEMOIRE: std::sync::Mutex<Option<EnAttente>> = std::sync::Mutex::new(None);

    fn memoire() -> std::sync::MutexGuard<'static, Option<EnAttente>> {
        MEMOIRE.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// One lock for every read-modify-write of the cut's file and memory. Never taken while holding `MEMOIRE`.
    static FICHIER_VERROU: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn verrou_fichier() -> std::sync::MutexGuard<'static, ()> {
        FICHIER_VERROU.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// When the waiting cut was last sent (seconds since 1970 UTC); None = not since this start.
    static DERNIER_ENVOI: std::sync::Mutex<Option<u64>> = std::sync::Mutex::new(None);

    fn dernier_envoi() -> std::sync::MutexGuard<'static, Option<u64>> {
        DERNIER_ENVOI.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Fixed event names only: never the token, the address, a reference or a password.
    fn journal(evenement: &'static str) {
        hbb_common::log::warn!("informatech coupure: {evenement}");
    }

    /// « Couper l'accès » (condition 1: no argument; what is written comes from this service alone). Blocking: the IPC
    /// handler runs it with `spawn_blocking`. Condition 7: a second click that waited while a cut ran gets that
    /// cut's answer; nothing runs twice.
    pub(crate) fn couper() -> CoupeFaite {
        let avant = faites().0;
        let _un = serie();
        let (n, derniere) = *faites();
        if n != avant {
            return derniere;
        }
        let fait = couper_ici();
        *faites() = (n.wrapping_add(1), fait);
        fait
    }

    /// Condition 7: « Arrêter l'accès permanent » under the same lock as the cut.
    pub(crate) fn arreter_permanent() -> crate::informatech_acces::ArretFait {
        let _un = serie();
        crate::informatech_acces::service::arreter_permanent()
    }

    /// The cut itself, under `SERIE`. The order is the ruling's (condition 2) and each step is attempted whatever
    /// the others did. The answer is fixed after (c), before the file and the server.
    fn couper_ici() -> CoupeFaite {
        // The access this cut is for, read before anything is forgotten. None: no token here, or not trusted.
        let acces = crate::informatech_rotation::acces();
        // Marked before AND after the new password: a login that read the old password between the two marks kept
        // the first count, so the second catches it.
        marquer();
        // (a)
        let mot_de_passe = changer_mot_de_passe();
        marquer();
        // Condition 5.
        let oublie = oublier_autres_entrees();
        // (b)
        let _ = fermer_connexions();
        // (c)
        marquer();
        let personne = fermer_connexions();
        let fait = coupe_faite(mot_de_passe, personne, oublie);
        journal(match fait {
            CoupeFaite::Coupe => "the client cut the access on this PC",
            CoupeFaite::NonCoupe => "the client's cut did not go through on this PC",
        });
        // (d), then (e) on a thread of its own: the window never waits on the server.
        if let Some((url, jeton)) = acces {
            let attente = garder(url, jeton);
            std::thread::spawn(move || envoyer_et_ranger(&attente));
        }
        fait
    }

    /// (a): the password of `--password-random` (the same function, never a copy), applied as the rotation applies
    /// one, then read back (condition 3).
    fn changer_mot_de_passe() -> bool {
        use hbb_common::config::Config;
        let sur_disque = || std::fs::read_to_string(Config::file()).ok().and_then(|t| mot_de_passe_sur_disque(&t));
        let (memoire_avant, disque_avant) = (Config::get_local_permanent_password_storage_and_salt(), sur_disque());
        let applique = Config::set_permanent_password(&crate::common::informatech_mot_de_passe_aleatoire());
        let (memoire_apres, disque_apres) = (Config::get_local_permanent_password_storage_and_salt(), sur_disque());
        let persiste = mot_de_passe_persiste(applique, &memoire_avant, &memoire_apres, disque_avant.as_ref(), disque_apres.as_ref());
        if !persiste {
            journal("the new password is not both in force and on disk");
        }
        persiste
    }

    /// Condition 5, each named. The one-time password: this engine never accepts it (connection.rs
    /// `informatech_mot_de_passe`, R1); a new one is drawn anyway. The standing agreement: memory forgets it and the
    /// file's copy follows, so nothing enters without a click. The access itself: the token goes; true only when this
    /// service can read no state any more (no rotation, no post, and every login refused for want of a token).
    fn oublier_autres_entrees() -> bool {
        hbb_common::password_security::update_temporary_password();
        crate::informatech_acces::service::oublier_accord();
        let oublie = crate::informatech_rotation::oublier_acces();
        if !oublie {
            journal("the access's state could not be erased");
        }
        oublie
    }

    /// (b), (c): the marks above close every connection that gave its password before them, whatever its stage; this
    /// waits for their own loops. True = nobody is left: no authorized connection, no request window, no login.
    fn fermer_connexions() -> bool {
        let fin = Instant::now() + ATTENTE_FERMETURE;
        loop {
            if crate::server::informatech_nb_connexions_autorisees() == 0 && crate::informatech_acces::Place::libre() {
                return true;
            }
            if Instant::now() >= fin {
                journal("a connection is still there after the cut's wait");
                return false;
            }
            std::thread::sleep(PAS_FERMETURE);
        }
    }

    /// (d): the cut is kept for the retry, in memory whatever the disk says (condition 4), and published for the Hub
    /// (condition 9). A cut of this same access already waiting keeps its reference: one per cut the server has not had.
    fn garder(url: String, jeton: String) -> EnAttente {
        let e = empreinte(&jeton);
        let a = {
            let _f = verrou_fichier();
            let deja = en_attente().filter(|d| d.coupure.empreinte == e);
            let a = deja.unwrap_or_else(|| EnAttente { coupure: Coupure { reference: nouvelle_reference(), t: maintenant_s(), empreinte: e }, url, jeton });
            *memoire() = Some(a.clone());
            if !ecrire(Some(&a)) {
                journal("the cut could not be written: it is sent again while this service runs only");
            }
            a
        };
        publier(&a.coupure, ETAT_EN_ATTENTE);
        a
    }

    /// The waiting cut: memory, else the file (after a start).
    fn en_attente() -> Option<EnAttente> {
        let m = memoire().clone();
        m.or_else(lire)
    }

    /// For the rotation: the client cut the access of this token and the server has not had it yet. Only reached when
    /// the state could not be erased at the cut: nothing is rotated, posted or asked for that access.
    pub(crate) fn acces_coupe(jeton: &str) -> bool {
        en_attente().is_some_and(|a| !coupure_remplacee(&a.coupure, jeton))
    }

    /// For the rotation: runs `f` only if no cut was marked since `coupes_avant` was read, under the cut's lock. None
    /// = a cut came meanwhile: the rotation's new password is not applied over the cut's, and its state is not
    /// written back over the one the cut erased.
    pub(crate) fn si_pas_coupe<R>(coupes_avant: u64, f: impl FnOnce() -> R) -> Option<R> {
        let _un = serie();
        (coupes() == coupes_avant).then(f)
    }

    fn lire() -> Option<EnAttente> {
        use crate::informatech_journal::Niveau;
        let p = crate::informatech_rotation::dossier_fiable()?.join(FICHIER);
        if crate::informatech_rotation::niveau(&p) != Niveau::Fiable {
            return None;
        }
        lire_en_attente(&std::fs::read(&p).ok()?)
    }

    /// Some: written as the pauses are, to a brand-new temporary file of the trusted folder, then renamed over the old
    /// one. None: the one plain file goes. A file that is not trusted is never touched. False = not done.
    fn ecrire(a: Option<&EnAttente>) -> bool {
        use crate::informatech_journal::Niveau;
        let fait = (|| -> Option<()> {
            let d = crate::informatech_rotation::dossier_fiable()?;
            let cible = d.join(FICHIER);
            let niveau = crate::informatech_rotation::niveau(&cible);
            if niveau == Niveau::Douteux {
                return None;
            }
            let Some(a) = a else {
                return if niveau == Niveau::Absent { Some(()) } else { std::fs::remove_file(&cible).ok() };
            };
            let tmp = d.join(TEMPORAIRE);
            match std::fs::symlink_metadata(&tmp) {
                Ok(m) if m.is_file() => std::fs::remove_file(&tmp).ok()?,
                Ok(_) => return None,
                Err(_) => {}
            }
            crate::informatech_rotation::ecrire_neuf(&tmp, &octets_en_attente(a)).ok()?;
            std::fs::rename(&tmp, &cible).ok()
        })();
        fait.is_some()
    }

    /// Condition 9: written by this SYSTEM service only, in the stop's key, created the same way: under
    /// HKLM\SOFTWARE with inherited rights, so users read it and only SYSTEM and Administrators write it. No DACL is
    /// ever set here.
    fn publier(c: &Coupure, etat: &'static str) {
        use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
        let ecrit = RegKey::predef(HKEY_LOCAL_MACHINE).create_subkey(crate::informatech_acces::service::CLE_SANS_CLIC).and_then(|(cle, _)| {
            cle.set_value(VALEUR_REFERENCE, &c.reference)?;
            cle.set_value(VALEUR_ACCES, &c.empreinte)?;
            cle.set_value(VALEUR_T, &c.t)?;
            cle.set_value(VALEUR_ETAT, &etat)
        });
        if ecrit.is_err() {
            journal("the cut's registry values could not be written");
        }
    }

    fn retirer_publication() {
        use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
        let Ok((cle, _)) = RegKey::predef(HKEY_LOCAL_MACHINE).create_subkey(crate::informatech_acces::service::CLE_SANS_CLIC) else {
            journal("the cut's registry values could not be removed");
            return;
        };
        for valeur in [VALEUR_REFERENCE, VALEUR_ACCES, VALEUR_T, VALEUR_ETAT] {
            match cle.delete_value(valeur) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => journal("a registry value of the cut could not be removed"),
                _ => {}
            }
        }
    }

    fn acces_publie() -> Option<String> {
        use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
        let cle = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(crate::informatech_acces::service::CLE_SANS_CLIC).ok()?;
        cle.get_value::<String, _>(VALEUR_ACCES).ok()
    }

    /// (e): the rotation's client rules (https only, Windows' certificates, no redirect), 5 s for the whole call, on
    /// a small runtime of its own. True = the server has it (2xx) or had already withdrawn it (410).
    fn envoyer(a: &EnAttente) -> bool {
        let Ok(rt) = hbb_common::tokio::runtime::Builder::new_current_thread().enable_all().build() else {
            return false;
        };
        rt.block_on(async {
            let Ok(client) = reqwest::Client::builder()
                .timeout(Duration::from_secs(crate::informatech_acces::DELAI_VALIDE_S))
                .redirect(reqwest::redirect::Policy::none())
                .https_only(true)
                .build()
            else {
                return false;
            };
            let r = client.post(format!("{}/v1/acces/retirer", a.url)).json(&corps_retirer(&a.jeton)).send().await;
            retrait_fini(r.ok().map(|r| r.status().as_u16()))
        })
    }

    /// (e), and conditions 6 and 13: once the server has it, the record is dropped (only if it is still this cut), so
    /// nothing is sent twice, and the publication says `livree`.
    fn envoyer_et_ranger(a: &EnAttente) {
        *dernier_envoi() = Some(maintenant_s());
        if !envoyer(a) {
            journal("the cut is not delivered yet");
            return;
        }
        journal("the cut is delivered to the server");
        let meme = {
            let _f = verrou_fichier();
            let meme = en_attente().is_some_and(|d| d.coupure.reference == a.coupure.reference);
            if meme {
                *memoire() = None;
                if !ecrire(None) {
                    journal("the delivered cut could not be removed from disk");
                }
            }
            meme
        };
        if meme {
            publier(&a.coupure, ETAT_LIVREE);
        }
    }

    /// Condition 6: a new opening replaced the access that was cut. The record goes (only if it is still this cut)
    /// and its publication with it. Nothing is sent, and no password is touched.
    fn abandonner(a: &EnAttente) {
        {
            let _f = verrou_fichier();
            if en_attente().is_some_and(|d| d.coupure.reference == a.coupure.reference) {
                *memoire() = None;
                if !ecrire(None) {
                    journal("the replaced cut could not be removed from disk");
                }
            }
        }
        retirer_publication();
    }

    /// Condition 9, at each service start: a waiting cut is published again only while its access is still the one
    /// this PC last had (no token now, or the same one). The first `tour` drops the rest.
    pub(crate) fn publier_au_demarrage(jeton_present: Option<&str>) {
        if let Some(a) = en_attente() {
            if tour_decide(&a.coupure, jeton_present, None, maintenant_s()) != Tour::Abandonner {
                publier(&a.coupure, ETAT_EN_ATTENTE);
            }
        }
    }

    /// One turn of the service's clock (the rotation's loop, every 15 s), with the token the engine holds now, if
    /// any. Never draws a password (condition 6: nothing re-randomizes at a start once a new access is open).
    pub(crate) fn tour(jeton_present: Option<&str>) {
        let Some(a) = en_attente() else {
            if publication_perimee(acces_publie().as_deref(), jeton_present) {
                retirer_publication();
            }
            return;
        };
        let dernier = *dernier_envoi();
        match tour_decide(&a.coupure, jeton_present, dernier, maintenant_s()) {
            Tour::Rien => {}
            Tour::Abandonner => {
                journal("a new opening replaced the access that was cut: its cut is dropped");
                abandonner(&a);
            }
            Tour::Envoyer => {
                // The state of the access that was cut is still there (it could not be erased at the cut): tried again.
                if jeton_present.is_some() {
                    let _ = crate::informatech_rotation::oublier_acces();
                }
                envoyer_et_ranger(&a);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(texte: &str) -> String {
        texte.replace("\r\n", "\n")
    }

    /// From the first `debut` of `texte` to the next `fin` after it (never a fixed width: the sources hold « »).
    fn jusqua<'a>(texte: &'a str, debut: &str, fin: &str) -> &'a str {
        let d = texte.find(debut).unwrap_or_else(|| panic!("not found: {debut}"));
        &texte[d..d + texte[d..].find(fin).unwrap_or_else(|| panic!("no end after: {debut}"))]
    }

    /// The body of a function of this file's `service` module, by its first line. `find`: the module comes before
    /// these tests, which quote its name.
    fn corps(src: &str, debut: &str) -> String {
        let service = &src[src.find("pub(crate) mod service {").expect("service")..];
        jusqua(service, debut, "\n    }\n").to_owned()
    }

    /// Condition 1: the request carries nothing. The variant has no field, the service's entry takes no argument, and
    /// the IPC handler passes it nothing: the password, the address and the token are the service's own. The caller
    /// checks are the stop's (same pipe, same handler list), no wider.
    #[test]
    fn condition_1_the_request_is_empty_and_lower_only() {
        let ipc = source(include_str!("ipc.rs"));
        assert!(ipc.contains("\n    InformatechCouper,\n"), "a unit variant");
        assert!(!ipc.contains("InformatechCouper(") && !ipc.contains("InformatechCouper {"));
        let poignee = jusqua(&ipc, "Data::InformatechCouper => {", "\n        }\n");
        assert!(poignee.contains("tokio::task::spawn_blocking(crate::informatech_coupure::service::couper)"));
        assert!(poignee.contains(".unwrap_or(crate::informatech_coupure::CoupeFaite::NonCoupe)"), "a cut that could not run is « not cut »");
        assert!(poignee.contains("stream.send(&Data::InformatechCoupeFaite(fait))"));
        let src = source(include_str!("informatech_coupure.rs"));
        assert!(src.contains("    pub(crate) fn couper() -> CoupeFaite {\n"));
        assert!(src.contains("    fn couper_ici() -> CoupeFaite {\n"));
        // The client side asks with the empty variant and reads the answer's variant only.
        let client = jusqua(&ipc, "pub async fn informatech_couper_acces() -> crate::informatech_coupure::CoupeFaite {", "\n}\n");
        assert!(client.contains("c.send(&Data::InformatechCouper).await"));
        assert!(client.contains("Ok(Some(Data::InformatechCoupeFaite(fait))) => return fait,"));
        // The words the window reads, and the key it asks with.
        assert_eq!([CoupeFaite::Coupe.mot(), CoupeFaite::NonCoupe.mot()], ["coupe", "non-coupe"]);
        let ffi = source(include_str!("flutter_ffi.rs"));
        let cle = jusqua(&ffi, "} else if key == \"informatech-couper-acces\" {", "} else if key == \"informatech-version\" {");
        assert!(cle.contains("return crate::ipc::informatech_couper_acces().mot().to_owned();"));
        assert!(cle.contains("return crate::informatech_coupure::CoupeFaite::NonCoupe.mot().to_owned();"));
    }

    /// Condition 2: the PC first, in the ruling's order, and the PC never waits on the server. By source: (a) the
    /// password of `--password-random`, the other ways in, (b) close, (c) close again, the answer, (d) the record,
    /// (e) the server on a thread of its own.
    #[test]
    fn condition_2_the_pc_first_and_never_waiting_on_the_server() {
        let src = source(include_str!("informatech_coupure.rs"));
        let c = corps(&src, "    fn couper_ici() -> CoupeFaite {\n");
        let place = |quoi: &str| c.find(quoi).unwrap_or_else(|| panic!("not found: {quoi}"));
        let a = place("let mot_de_passe = changer_mot_de_passe();");
        let autres = place("let oublie = oublier_autres_entrees();");
        let b = place("let _ = fermer_connexions();");
        let cc = place("let personne = fermer_connexions();");
        let reponse = place("let fait = coupe_faite(mot_de_passe, personne, oublie);");
        let d = place("let attente = garder(url, jeton);");
        let e = place("std::thread::spawn(move || envoyer_et_ranger(&attente));");
        assert!(a < autres && autres < b && b < cc && cc < reponse && reponse < d && d < e, "{c}");
        // Marked before and after the new password, and again before the second close.
        let marques: Vec<usize> = c.match_indices("marquer();").map(|(i, _)| i).collect();
        assert_eq!(marques.len(), 3);
        assert!(marques[0] < a && a < marques[1] && marques[1] < b && b < marques[2] && marques[2] < cc);
        // The token is read before anything is forgotten, and no step is skipped on another's failure.
        assert!(place("let acces = crate::informatech_rotation::acces();") < marques[0]);
        assert!(!c.contains("return") && !c.contains('?'), "{c}");
        // Nothing of the network before the answer: the only call to the server is in `envoyer`, and the cut reaches
        // it through the spawned thread alone.
        assert_eq!(c.matches("envoyer").count(), 1);
        assert_eq!(src[..src.find("#[cfg(test)]\nmod tests {").unwrap()].matches(".send().await").count(), 1);
        // (a) is the function of `--password-random`, not a copy.
        let mdp = corps(&src, "    fn changer_mot_de_passe() -> bool {\n");
        assert!(mdp.contains("Config::set_permanent_password(&crate::common::informatech_mot_de_passe_aleatoire())"));
        let commun = source(include_str!("common.rs"));
        assert!(commun.contains("(Some(\"--password-random\"), 1) => Ok(informatech_mot_de_passe_aleatoire()),"));
        // The answer needs the three, and nothing else.
        for (m, p, o) in [(false, true, true), (true, false, true), (true, true, false), (false, false, false)] {
            assert_eq!(coupe_faite(m, p, o), CoupeFaite::NonCoupe, "{m} {p} {o}");
        }
        assert_eq!(coupe_faite(true, true, true), CoupeFaite::Coupe);
    }

    /// Condition 3: « coupé » means persisted. In force in the service AND read back from the engine's config on disk.
    #[test]
    fn condition_3_the_new_password_is_read_back_from_disk() {
        let s = |p: &str| (p.to_owned(), "sel".to_owned());
        let (vieux, neuf) = (s("00AAAA"), s("00BBBB"));
        // In force and on disk.
        assert!(mot_de_passe_persiste(true, &vieux, &neuf, Some(&vieux), Some(&neuf)));
        // Memory and disk need not spell a storage alike: each side is compared with itself.
        assert!(mot_de_passe_persiste(true, &vieux, &neuf, Some(&s("00XXXX")), Some(&s("00YYYY"))));
        // No password and no file before: the new one counts.
        assert!(mot_de_passe_persiste(true, &s(""), &neuf, None, Some(&neuf)));
        // Memory only: the disk still holds the old storage, or does not read after the change.
        assert!(!mot_de_passe_persiste(true, &vieux, &neuf, Some(&vieux), Some(&vieux)), "disk unchanged");
        assert!(!mot_de_passe_persiste(true, &vieux, &neuf, Some(&vieux), None), "disk unreadable");
        assert!(!mot_de_passe_persiste(true, &vieux, &neuf, Some(&vieux), Some(&s(""))), "no password on disk");
        // Not taken by the service (changing the password is disabled), or memory unchanged.
        assert!(!mot_de_passe_persiste(false, &vieux, &neuf, Some(&vieux), Some(&neuf)));
        assert!(!mot_de_passe_persiste(true, &vieux, &vieux, Some(&vieux), Some(&neuf)));
        assert!(!mot_de_passe_persiste(true, &vieux, &s(""), Some(&vieux), Some(&neuf)));
        // The file's text.
        let fichier = "enc_id = '00abc'\npassword = '00BBBB'\nsalt = 'sel'\nkey_confirmed = true\n\n[keys_confirmed]\nrs-ny = true\n";
        assert_eq!(mot_de_passe_sur_disque(fichier), Some(neuf.clone()));
        assert_eq!(mot_de_passe_sur_disque("enc_id = \"00abc\"\n"), Some(("".to_owned(), "".to_owned())), "no password line");
        assert_eq!(mot_de_passe_sur_disque("password = '00BB"), None, "cut short");
        assert_eq!(mot_de_passe_sur_disque("password = 12\nsalt = 'sel'\n"), Some(("".to_owned(), "sel".to_owned())), "not a string");
        // By source: read before and after, around the one change, from the engine's own config file.
        let src = source(include_str!("informatech_coupure.rs"));
        let c = corps(&src, "    fn changer_mot_de_passe() -> bool {\n");
        assert!(c.contains("std::fs::read_to_string(Config::file())"));
        let avant = c.find("let (memoire_avant, disque_avant) =").expect("before");
        let change = c.find("Config::set_permanent_password(").expect("change");
        let apres = c.find("let (memoire_apres, disque_apres) =").expect("after");
        assert!(avant < change && change < apres);
        assert_eq!(c.matches("Config::set_permanent_password(").count(), 1);
    }

    /// Condition 5: every other way in goes too, each named. The one-time password; the standing agreement; the
    /// access's own state (so no rotation can post a password for it, and no login passes I1); and every connection
    /// at whatever stage: authorized, at its request window, or a login still on its way.
    #[test]
    fn condition_5_every_other_way_in_goes_too() {
        let src = source(include_str!("informatech_coupure.rs"));
        let c = corps(&src, "    fn oublier_autres_entrees() -> bool {\n");
        for entree in [
            "hbb_common::password_security::update_temporary_password();",
            "crate::informatech_acces::service::oublier_accord();",
            "let oublie = crate::informatech_rotation::oublier_acces();",
        ] {
            assert!(c.contains(entree), "{entree}");
        }
        // The one-time password is never accepted by this engine anyway (R1): only the local permanent storage.
        let tout = source(include_str!("server/connection.rs"));
        let conn = &tout[..tout.find("#[cfg(test)]").expect("test module")];
        let verif = jusqua(conn, "    fn informatech_mot_de_passe(&mut self) -> bool {\n", "\n    }\n");
        assert!(verif.contains("Config::get_local_permanent_password_storage_and_salt()") && !verif.contains("temporary_password"));
        // The count is read BEFORE the stored password is.
        assert!(verif.find("self.informatech_coupes = crate::informatech_coupure::coupes();").expect("count") < verif.find("Config::get_local_permanent_password_storage_and_salt()").unwrap());
        // The standing agreement: memory forgets it (a call already out is ignored), the file's copy follows.
        let acces = source(include_str!("informatech_acces.rs"));
        let oubli = jusqua(&acces, "    pub(crate) fn oublier_accord() {\n", "\n    }\n");
        assert!(oubli.contains("connu.0 = connu.0.wrapping_add(1);") && oubli.contains("connu.1 = None;") && oubli.contains("garder_accord();"));
        // The access's state: erased, and true only when no state reads any more.
        let rotation = source(include_str!("informatech_rotation.rs"));
        let oublier = jusqua(&rotation, "pub(crate) fn oublier_acces() -> bool {\n", "\n}\n");
        assert!(oublier.find("effacer_fichier()").expect("erase") < oublier.find("regarder().1.is_none()").expect("read again"));
        // The connections: closed by their own loop every second, refused at the door after the server's answer,
        // and refused at the click.
        let coupee = jusqua(conn, "    fn informatech_coupee(&self) -> bool {\n", "\n    }\n");
        assert!(coupee.contains("self.informatech_place.is_some() && crate::informatech_coupure::coupes() != self.informatech_coupes"));
        let tic = &conn[conn.find("_ = second_timer.tick() => {").expect("timer")..];
        let ferme = jusqua(tic, "if conn.informatech_coupee() {", "break;");
        assert!(tic.find("if conn.informatech_coupee() {").unwrap() < tic.find("if let Some(texte) = conn.informatech_pendant() {").expect("same timer"));
        assert!(ferme.contains("conn.informatech_fermer_fenetre(crate::informatech_journal::Reponse::SansReponse, false).await;"));
        assert!(ferme.contains("conn.on_close(\"informatech: the client cut the access\", false).await;"));
        let porte = jusqua(conn, "async fn informatech_apres_mot_de_passe(&mut self) -> bool {", "\n    }\n");
        let refuse = porte.find("if crate::informatech_coupure::coupes() != self.informatech_coupes {").expect("door");
        assert!(porte.find("let Some((jeton, reponse)) = demande else {").unwrap() < refuse, "after the server call");
        assert!(refuse < porte.find("match entree(&reponse").unwrap(), "before anything lets it in");
        let clic = jusqua(conn, "    async fn informatech_clic(&mut self) -> Option<bool> {\n", "\n    }\n");
        assert!(clic.find("let refus = if self.informatech_coupee() {").expect("click") < clic.find("let f = self.informatech_fenetre.take()?;").expect("window taken"));
    }

    fn coupure(jeton: &str) -> Coupure {
        Coupure { reference: "0123456789abcdef".into(), t: 1_766_400_000, empreinte: empreinte(jeton) }
    }

    /// Condition 6: retries never touch a newer access. The retry carries the token of the access it cut; it stops
    /// for good on a 2xx or a 410, and as soon as a new opening replaces that access; nothing draws a password at a
    /// start; the old record never applies to a new access.
    #[test]
    fn condition_6_retries_never_touch_a_newer_access() {
        let c = coupure("tok-A");
        let t = 1_766_400_000u64;
        // The engine holds no token (the cut erased it), or still the same one: sent at once, then every 5 minutes.
        for present in [None, Some("tok-A")] {
            assert_eq!(tour_decide(&c, present, None, t), Tour::Envoyer, "{present:?}: at once, and after a start");
            assert_eq!(tour_decide(&c, present, Some(t), t + crate::informatech_acces::RELANCE_ARRET_S - 1), Tour::Rien);
            assert_eq!(tour_decide(&c, present, Some(t), t + crate::informatech_acces::RELANCE_ARRET_S), Tour::Envoyer);
            assert_eq!(tour_decide(&c, present, Some(t), t - 1), Tour::Envoyer, "clock moved back");
        }
        // A new opening: dropped, whatever the clock says, and never sent.
        for dernier in [None, Some(t), Some(t - 3600)] {
            assert_eq!(tour_decide(&c, Some("tok-B"), dernier, t), Tour::Abandonner, "{dernier:?}");
        }
        assert!(coupure_remplacee(&c, "tok-B") && !coupure_remplacee(&c, "tok-A"));
        // It stops for good on a 2xx or a 410; anything else leaves it waiting.
        for fini in [Some(200), Some(204), Some(410)] {
            assert!(retrait_fini(fini), "{fini:?}");
        }
        for attend in [None, Some(400), Some(401), Some(404), Some(429), Some(500), Some(301)] {
            assert!(!retrait_fini(attend), "{attend:?}");
        }
        // The request carries the token of the access that was cut, and nothing else (no motif: the client's cut).
        assert_eq!(corps_retirer("tok-A"), serde_json::json!({ "jeton": "tok-A" }));
        // The record holds that token and its address; one that is not ours starts nothing.
        let a = EnAttente { coupure: c.clone(), url: "https://informatech-hub.example".into(), jeton: "tok-A".into() };
        assert_eq!(lire_en_attente(&octets_en_attente(&a)), Some(a.clone()));
        assert!(octets_en_attente(&a).len() < MAX_FICHIER);
        let autre_jeton = EnAttente { jeton: "tok-B".into(), ..a.clone() };
        let http = EnAttente { url: "http://informatech-hub.example".into(), ..a.clone() };
        let sans_jeton = EnAttente { jeton: String::new(), ..a.clone() };
        let ref_fausse = EnAttente { coupure: Coupure { reference: "0123456789ABCDEF".into(), ..c.clone() }, ..a.clone() };
        for (pas_a_nous, pourquoi) in [(&autre_jeton, "fingerprint of another token"), (&http, "not https"), (&sans_jeton, "no token"), (&ref_fausse, "reference")] {
            assert_eq!(lire_en_attente(&octets_en_attente(pas_a_nous)), None, "{pourquoi}");
        }
        for octets in [&b""[..], b"[]", b"null", b"{}", br#"{"coupure":"oui"}"#] {
            assert_eq!(lire_en_attente(octets), None, "{}", String::from_utf8_lossy(octets));
        }
        assert_eq!(lire_en_attente(&vec![b' '; MAX_FICHIER + 1]), None, "too big");
        // The published cut names its access: removed once another token is held, kept with none or the same.
        let publie = empreinte("tok-A");
        assert!(publication_perimee(Some(&publie), Some("tok-B")));
        assert!(!publication_perimee(Some(&publie), Some("tok-A")));
        assert!(!publication_perimee(Some(&publie), None));
        assert!(!publication_perimee(None, Some("tok-B")));
        // By source: the turn and the start never draw or set a password, and the drop sends nothing.
        let src = source(include_str!("informatech_coupure.rs"));
        for f in ["    pub(crate) fn tour(jeton_present: Option<&str>) {\n", "    pub(crate) fn publier_au_demarrage(jeton_present: Option<&str>) {\n", "    fn abandonner(a: &EnAttente) {\n", "    fn envoyer_et_ranger(a: &EnAttente) {\n"] {
            let c = corps(&src, f);
            assert!(!c.contains("mot_de_passe") && !c.contains("password") && !c.contains("marquer()"), "{f}");
        }
        assert!(!corps(&src, "    fn abandonner(a: &EnAttente) {\n").contains("envoyer"));
        // The record is dropped only if it is still this cut's.
        for f in ["    fn abandonner(a: &EnAttente) {\n", "    fn envoyer_et_ranger(a: &EnAttente) {\n"] {
            assert!(corps(&src, f).contains("d.coupure.reference == a.coupure.reference"), "{f}");
        }
        // The rotation: a step in flight never puts back what the cut removed, and nothing runs for a cut access.
        let rotation = source(include_str!("informatech_rotation.rs"));
        let r = &rotation[..rotation.find("#[cfg(test)]\nmod tests {").expect("test module")];
        let boucle = &r[r.find("pub fn demarrer(nb_connexions: fn() -> usize) {").expect("loop")..];
        let compte = boucle.find("let coupes = crate::informatech_coupure::coupes();").expect("count");
        assert!(compte < boucle.find("let (niveaux, lu) = regarder();").expect("read"), "read before the state");
        assert!(boucle.contains("crate::informatech_coupure::service::tour(lu.as_ref().map(|e| e.jeton.as_str()));"));
        assert!(boucle.find("if crate::informatech_coupure::service::acces_coupe(&e.jeton) {").expect("skip") < boucle.find("let mut action = decider(").expect("decide"));
        assert!(boucle.contains("match pas(e, action, t, &mut Gardes(coupes)) {"));
        assert!(boucle.contains("crate::informatech_coupure::service::si_pas_coupe(coupes, || ecrire(&nouveau).is_err())"));
        assert!(r.contains("crate::informatech_coupure::service::si_pas_coupe(self.0, || Reels.appliquer(mot_de_passe)).unwrap_or(false)"));
    }

    /// Conditions 10 and 13: the reference is exactly 16 lower-case hex digits, one per cut, from the OS generator.
    #[test]
    fn conditions_10_13_the_reference_is_16_lower_case_hex() {
        let (a, b) = (nouvelle_reference(), nouvelle_reference());
        assert!(reference_valide(&a) && reference_valide(&b), "{a} {b}");
        assert_ne!(a, b, "one per cut");
        assert!(reference_valide("0123456789abcdef"));
        for fausse in ["", "0123456789abcde", "0123456789abcdef0", "0123456789ABCDEF", "0123456789abcdeg", "0123456789abcde ", "0123456789abcdéf"] {
            assert!(!reference_valide(fausse), "{fausse}");
        }
        let src = source(include_str!("informatech_coupure.rs"));
        assert!(src.contains("use hbb_common::rand::{rngs::OsRng, RngCore};\n    let mut b = [0u8; 8];\n    OsRng.fill_bytes(&mut b);"));
        // A cut of the same access still waiting keeps its reference.
        assert!(corps(&src, "    fn garder(url: String, jeton: String) -> EnAttente {\n").contains("let deja = en_attente().filter(|d| d.coupure.empreinte == e);"));
    }

    /// Condition 7: one at a time, a cut or a stop, in the service; a second click gets the first one's answer.
    #[test]
    fn condition_7_a_cut_and_a_stop_one_at_a_time() {
        let src = source(include_str!("informatech_coupure.rs"));
        let c = corps(&src, "    pub(crate) fn couper() -> CoupeFaite {\n");
        let avant = c.find("let avant = faites().0;").expect("count before the lock");
        let verrou = c.find("let _un = serie();").expect("lock");
        let deja = c.find("if n != avant {").expect("a cut ended meanwhile");
        let coupe = c.find("let fait = couper_ici();").expect("cut");
        assert!(avant < verrou && verrou < deja && deja < coupe);
        assert!(c[deja..coupe].contains("return derniere;"));
        let stop = corps(&src, "    pub(crate) fn arreter_permanent() -> crate::informatech_acces::ArretFait {\n");
        assert!(stop.find("let _un = serie();").expect("lock") < stop.find("crate::informatech_acces::service::arreter_permanent()").expect("stop"));
        let ipc = source(include_str!("ipc.rs"));
        assert!(ipc.contains("tokio::task::spawn_blocking(crate::informatech_coupure::service::arreter_permanent)"));
        assert!(!ipc.contains("spawn_blocking(crate::informatech_acces::service::arreter_permanent)"), "the stop never runs outside the lock");
    }

    /// Condition 9: published in the stop's key, by this service, with inherited rights (no DACL is set anywhere in
    /// this file): users read, only SYSTEM and Administrators write. The stop's own values are left alone.
    #[test]
    fn condition_9_published_in_the_stops_key() {
        let src = source(include_str!("informatech_coupure.rs"));
        let code = &src[..src.find("#[cfg(test)]\nmod tests {").unwrap()];
        assert_eq!(code.matches("crate::informatech_acces::service::CLE_SANS_CLIC").count(), 3, "written, removed, read: one key");
        assert_eq!(code.matches("RegKey::predef(HKEY_LOCAL_MACHINE)").count(), 3);
        for interdit in ["SetSecurity", "set_security", "icacls", "SECURITY_ATTRIBUTES", "create_subkey_with_flags", "HKEY_CURRENT_USER"] {
            assert!(!code.contains(interdit), "{interdit}");
        }
        let acces = source(include_str!("informatech_acces.rs"));
        assert!(acces.contains("    pub(crate) const CLE_SANS_CLIC: &str = r\"SOFTWARE\\InformaTech\\OPMD-sans-clic\";"));
        let valeurs = [VALEUR_REFERENCE, VALEUR_ACCES, VALEUR_T, VALEUR_ETAT];
        assert_eq!(valeurs, ["coupure", "coupureAcces", "coupureT", "coupureEtat"]);
        assert!(!valeurs.contains(&"etat") && !valeurs.contains(&"t"), "never the stop's values");
        assert_eq!([ETAT_EN_ATTENTE, ETAT_LIVREE], ["en-attente", "livree"]);
        // Published as waiting at the cut and at a start, as delivered once the server has it, removed on a new opening.
        assert!(corps(&src, "    fn garder(url: String, jeton: String) -> EnAttente {\n").contains("publier(&a.coupure, ETAT_EN_ATTENTE);"));
        assert!(corps(&src, "    pub(crate) fn publier_au_demarrage(jeton_present: Option<&str>) {\n").contains("!= Tour::Abandonner {\n                publier(&a.coupure, ETAT_EN_ATTENTE);"));
        assert!(corps(&src, "    fn envoyer_et_ranger(a: &EnAttente) {\n").contains("publier(&a.coupure, ETAT_LIVREE);"));
        assert!(corps(&src, "    fn abandonner(a: &EnAttente) {\n").contains("retirer_publication();"));
        let rotation = source(include_str!("informatech_rotation.rs"));
        assert!(rotation.contains("crate::informatech_coupure::service::publier_au_demarrage(regarder().1.as_ref().map(|e| e.jeton.as_str()));"));
    }
}
