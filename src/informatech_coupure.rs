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
//!   the window's own side adds `sans-reponse` when its wait runs out or its pipe breaks after the request left,
//!   which the service never says;
//! - (d) the cut is kept (its own file, memory if the disk refuses), and published for the Hub only when the answer
//!   is `coupe` (condition 9, option A): nothing here ever says « cut » of an access this PC did not cut;
//! - (e) `POST /v1/acces/retirer { jeton }`, sent again every 5 minutes and at each start until a 2xx or a 410, and
//!   dropped for good as soon as a new opening replaces that access (condition 6).
//!
//! While that record waits, the login door refuses the access it names, whatever else failed (condition 15).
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
    /// « Coupure non confirmée » (Styx, Yoda 23/12). Never an answer of the service, which keeps the two words above:
    /// the window's side alone sets it (ipc.rs `informatech_couper_acces`), when its 15 s wait runs out or its pipe
    /// breaks after the request left. The cut may be done, still running or failed: the service ends it whatever the
    /// pipe does.
    /// Where the outcome reads afterwards (Scylla's condition 2): the service publishes a cut in the stop's key
    /// (`coupure`, `coupureAcces`, `coupureEtat`) only when it computed `coupe`; those values there for this access
    /// mean « cut on this PC ». Not there: the cut did not go through, or this PC held no token, in which case
    /// nothing is published either and nothing tells the two apart.
    SansReponse,
}

impl CoupeFaite {
    /// The word the client app gets (`main_get_common`, key `informatech-couper-acces`). The window reads anything
    /// but these three, an empty answer included, as `non-coupe`: it never says « coupé » on a doubt.
    pub(crate) fn mot(self) -> &'static str {
        match self {
            CoupeFaite::Coupe => "coupe",
            CoupeFaite::NonCoupe => "non-coupe",
            CoupeFaite::SansReponse => "sans-reponse",
        }
    }
}

/// Conditions 3, 5 and 8: « coupé » only when the three are true on this PC. `mot_de_passe`: the new password is in
/// force and on disk. `personne`: no connection, request window or login is left. `oublie`: this service holds no
/// access any more, so no restart can rotate a password and post it for the access that was cut. The server's answer
/// and the cut's own file are never part of it (conditions 2, 4). Two words only: never `SansReponse`.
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

/// Condition 3 (Scylla's final word 3, Argos 3): what one read of the engine's config file gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Disque {
    /// No such file. Before the change this is « no password before »; after it, nothing persisted.
    Absent,
    /// The file is there and does not read or does not parse. Never counted for anything: fail closed.
    Illisible,
    Lu(Stockage),
}

/// Condition 3: only « not found » is an absent file; any other read error, or a text that does not parse, is
/// `Illisible`.
pub(crate) fn disque_lu(lecture: std::io::Result<String>) -> Disque {
    match lecture {
        Ok(texte) => mot_de_passe_sur_disque(&texte).map_or(Disque::Illisible, Disque::Lu),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Disque::Absent,
        Err(_) => Disque::Illisible,
    }
}

/// Condition 3: the new password counts only if the service took it (`applique`), the storage in memory is a new one,
/// and the file read back after the change holds a storage that is not the one it held before. A file that does not
/// read after the change, or that still holds the old storage, means memory only: the old password would be back
/// after a restart, so this is « not cut ». A file that did not read BEFORE the change proves nothing either (the
/// store may not have landed over an unknown content): « not cut » too; only a file that did not exist counts as
/// « none before ». Before/after on each side: memory and disk need not spell a storage alike.
pub(crate) fn mot_de_passe_persiste(applique: bool, memoire_avant: &Stockage, memoire_apres: &Stockage, disque_avant: &Disque, disque_apres: &Disque) -> bool {
    let en_memoire = applique && !memoire_apres.0.is_empty() && memoire_apres.0 != memoire_avant.0;
    let sur_disque = match (disque_avant, disque_apres) {
        (Disque::Absent, Disque::Lu(apres)) => !apres.0.is_empty(),
        (Disque::Lu(avant), Disque::Lu(apres)) => !apres.0.is_empty() && avant.0 != apres.0,
        _ => false,
    };
    en_memoire && sur_disque
}

/// Condition 10: one reference per cut, 16 lower-case hex digits from the OS generator. The server takes exactly that
/// shape as a per-machine dedupe key and answers 400 to a whole opening for anything else (condition 13).
pub(crate) fn nouvelle_reference() -> String {
    use std::fmt::Write;
    use hbb_common::rand::{rngs::OsRng, RngCore};
    let mut b = [0u8; 8];
    OsRng.fill_bytes(&mut b);
    b.iter().fold(String::with_capacity(16), |mut s, x| {
        let _ = write!(s, "{x:02x}");
        s
    })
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
    /// Option A (Scylla's final word 2, Argos 2): the service answered `coupe` for this cut. Only then is the cut
    /// published, as waiting, at a start, and as delivered. A record of a cut that did not go through on this PC is
    /// still kept and sent (the server withdraws the access), and nothing is said of it to the Hub.
    #[serde(default)]
    pub faite: bool,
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

/// Condition 15 (Scylla 23/12, from Argos's point 3): a cut of THIS access is waiting for the server. While it does,
/// the login door refuses that access whatever the count says: when the new password could not be set and the state
/// could not be erased, the old password and the token are both still there once the marks are past. It ends with
/// the record: delivered (the server then refuses the access itself) or replaced by a new opening.
pub(crate) fn coupure_de_cet_acces(attente: Option<&EnAttente>, jeton: &str) -> bool {
    attente.is_some_and(|a| !coupure_remplacee(&a.coupure, jeton))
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

/// Condition 9 (Scylla 3e7ccdd1): what is published as `coupureAcces`. Never the plain SHA-256 of the token, which is
/// the fingerprint this engine keeps for itself (`Coupure::empreinte`): the first 32 hex digits of
/// SHA-256("informatech-coupure-acces:" + token). The Hub computes the same from its own token and compares; one
/// test vector is pinned on both sides (here and in the Hub's card test).
pub(crate) const PREFIXE_ACCES_PUBLIE: &str = "informatech-coupure-acces:";

pub(crate) fn acces_publie_de(jeton: &str) -> String {
    let mut e = empreinte(&format!("{PREFIXE_ACCES_PUBLIE}{jeton}"));
    e.truncate(32);
    e
}

/// Condition 9: a published cut names its access (`coupureAcces`). It is removed once the engine holds the token of
/// another access; with no token, or the same one, it stays, so the Hub can still say who cut.
pub(crate) fn publication_perimee(acces_publie: Option<&str>, jeton_present: Option<&str>) -> bool {
    matches!((acces_publie, jeton_present), (Some(a), Some(j)) if a != acces_publie_de(j))
}

/// Condition 9: the cut in `HKLM\SOFTWARE\InformaTech\OPMD-sans-clic`, beside the stop's `etat` and `t`, which are
/// left as they are. `coupure`: the reference (the Hub's `enAttenteRef`). `coupureAcces`: `acces_publie_de` the token
/// of the access that was cut, so a Hub says « coupé » for that access only (it holds the token and compares).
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
    /// the others did. The answer is fixed after (c), before the file and the server; the last statement before it
    /// is given back is a mark (condition 14).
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
        journal(if fait == CoupeFaite::Coupe { "the client cut the access on this PC" } else { "the client's cut did not go through on this PC" });
        // (d), then (e) on a thread of its own: the window never waits on the server.
        if let Some((url, jeton)) = acces {
            let attente = garder(url, jeton, fait);
            std::thread::spawn(move || envoyer_et_ranger(&attente));
        }
        // Condition 14 (Argos 1): a fourth mark, once the record is kept and still under the lock. A rotation turn
        // that began after the third mark read that count and saw no waiting cut yet (memory is set in `garder`
        // only): this mark makes its password and its state fall, as the earlier ones do for the turns before.
        marquer();
        fait
    }

    /// (a): the password of `--password-random` (the same function, never a copy), applied as the rotation applies
    /// one, then read back (condition 3).
    fn changer_mot_de_passe() -> bool {
        use hbb_common::config::Config;
        let sur_disque = || disque_lu(std::fs::read_to_string(Config::file()));
        let (memoire_avant, disque_avant) = (Config::get_local_permanent_password_storage_and_salt(), sur_disque());
        let applique = Config::set_permanent_password(&crate::common::informatech_mot_de_passe_aleatoire());
        let (memoire_apres, disque_apres) = (Config::get_local_permanent_password_storage_and_salt(), sur_disque());
        let persiste = mot_de_passe_persiste(applique, &memoire_avant, &memoire_apres, &disque_avant, &disque_apres);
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

    /// (d): the cut is kept for the retry, in memory whatever the disk says (condition 4). A cut of this same access
    /// already waiting keeps its reference: one per cut the server has not had. Option A (condition 9): it is
    /// published for the Hub only when this cut's answer is `coupe`; on `non-coupe` nothing is claimed, and what an
    /// earlier cut published is taken back: the Hub keeps the open card while the record and its retry go on.
    fn garder(url: String, jeton: String, fait: CoupeFaite) -> EnAttente {
        let e = empreinte(&jeton);
        let faite = fait == CoupeFaite::Coupe;
        let a = {
            let _f = verrou_fichier();
            let deja = en_attente().filter(|d| d.coupure.empreinte == e);
            let a = EnAttente { faite, ..deja.unwrap_or_else(|| EnAttente { coupure: Coupure { reference: nouvelle_reference(), t: maintenant_s(), empreinte: e }, url, jeton, faite }) };
            *memoire() = Some(a.clone());
            if !ecrire(Some(&a)) {
                journal("the cut could not be written: it is sent again while this service runs only");
            }
            a
        };
        if a.faite {
            publier(&a, ETAT_EN_ATTENTE);
        } else {
            retirer_publication();
        }
        a
    }

    /// The waiting cut: memory, else the file (after a start).
    fn en_attente() -> Option<EnAttente> {
        let m = memoire().clone();
        m.or_else(lire)
    }

    /// For the rotation and the login door (condition 15): the client cut the access of this token and the server
    /// has not had it yet. Memory, else the file. Only reached when the state could not be erased at the cut: nothing
    /// is rotated, posted or asked for that access, and no login gets in with it. `MEMOIRE` is the one lock taken,
    /// and it is released before the file is read.
    pub(crate) fn acces_coupe(jeton: &str) -> bool {
        coupure_de_cet_acces(en_attente().as_ref(), jeton)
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
    /// ever set here. Called only for a cut this PC went through (`faite`, option A); `coupureAcces` is never the
    /// engine's own fingerprint of the token.
    fn publier(a: &EnAttente, etat: &'static str) {
        use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
        let ecrit = RegKey::predef(HKEY_LOCAL_MACHINE).create_subkey(crate::informatech_acces::service::CLE_SANS_CLIC).and_then(|(cle, _)| {
            cle.set_value(VALEUR_REFERENCE, &a.coupure.reference)?;
            cle.set_value(VALEUR_ACCES, &acces_publie_de(&a.jeton))?;
            cle.set_value(VALEUR_T, &a.coupure.t)?;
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
    /// nothing is sent twice, and the publication says `livree` (option A: only of a cut this PC went through).
    fn envoyer_et_ranger(a: &EnAttente) {
        *dernier_envoi() = Some(maintenant_s());
        if !envoyer(a) {
            journal("the cut is not delivered yet");
            return;
        }
        journal("the cut is delivered to the server");
        let meme = {
            let _f = verrou_fichier();
            let meme = en_attente().filter(|d| d.coupure.reference == a.coupure.reference);
            if meme.is_some() {
                // Condition 15 (Scylla 23/12): marked BEFORE the record goes. From here the door no longer refuses
                // by the record and trusts the server's answer: a login that read its count before this mark is
                // refused by the count, one that read it after asked the server after it had the cut. No `SERIE`
                // here: this holds the file lock, and the cut takes `SERIE` first.
                marquer();
                *memoire() = None;
                if !ecrire(None) {
                    journal("the delivered cut could not be removed from disk");
                }
            }
            meme
        };
        if let Some(d) = meme.filter(|d| d.faite) {
            publier(&d, ETAT_LIVREE);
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

    /// Condition 9, at each service start: a waiting cut is published again only if this PC went through it (option
    /// A) and while its access is still the one this PC last had (no token now, or the same one). The first `tour`
    /// drops the rest.
    pub(crate) fn publier_au_demarrage(jeton_present: Option<&str>) {
        if let Some(a) = en_attente() {
            if a.faite && tour_decide(&a.coupure, jeton_present, None, maintenant_s()) != Tour::Abandonner {
                publier(&a, ETAT_EN_ATTENTE);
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
        assert!(client.contains("Some(Ok(Some(Data::InformatechCoupeFaite(fait)))) => return fait,"));
        // The words the window reads, and the key it asks with. Three words, each its own (Yoda 23/12).
        assert_eq!([CoupeFaite::Coupe.mot(), CoupeFaite::NonCoupe.mot(), CoupeFaite::SansReponse.mot()], ["coupe", "non-coupe", "sans-reponse"]);
        assert!(CoupeFaite::SansReponse != CoupeFaite::Coupe && CoupeFaite::SansReponse != CoupeFaite::NonCoupe);
        // « sans-reponse » is the window's side alone, and only once the request left: its wait ran out, or the pipe
        // broke after the send (the outcome is unknown, Scylla's re-check of 93d73cf8). No service and a pipe error
        // before or at the send stay « not cut »: nothing left this window.
        let pas_de_service = client.find("let Ok(mut c) = connect(1_000, \"\").await else {\n        return CoupeFaite::NonCoupe;").expect("no service");
        let envoi = client.find("if c.send(&Data::InformatechCouper).await.is_err() {\n        return CoupeFaite::NonCoupe;").expect("send");
        let attente = client.find("match c.next_timeout2(reste.as_millis().max(1) as u64).await {").expect("wait");
        let casse = client.find("Some(Err(_)) => break,").expect("pipe error after the send");
        assert_eq!(client.matches("return CoupeFaite::NonCoupe").count(), 2, "no service, send refused: nothing after the send");
        let ecoule = client.find("None => break,").expect("wait over");
        let sans = client.find("CoupeFaite::SansReponse").expect("third word");
        assert!(pas_de_service < envoi && envoi < attente && attente < casse && casse < ecoule && ecoule < sans, "{client}");
        assert!(client.trim_end().ends_with("    }\n    CoupeFaite::SansReponse"), "leaving the wait loop is the one way to it");
        assert_eq!(client.matches("SansReponse").count(), 1);
        // The service keeps two words: its rule never gives the third, its handler falls back on « not cut », and
        // nothing of the service's side names the third.
        for (m, p, o) in [(false, false, false), (false, false, true), (false, true, false), (false, true, true), (true, false, false), (true, false, true), (true, true, false), (true, true, true)] {
            assert_ne!(coupe_faite(m, p, o), CoupeFaite::SansReponse, "{m} {p} {o}");
        }
        assert_eq!(ipc.matches("CoupeFaite::SansReponse").count(), 1, "only in the window's wait");
        let code = &src[..src.find("#[cfg(test)]\nmod tests {").expect("tests")];
        assert_eq!(code.matches("CoupeFaite::SansReponse").count(), 1, "its word, nothing else");
        assert!(code.contains("            CoupeFaite::SansReponse => \"sans-reponse\","));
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
        let d = place("let attente = garder(url, jeton, fait);");
        let e = place("std::thread::spawn(move || envoyer_et_ranger(&attente));");
        assert!(a < autres && autres < b && b < cc && cc < reponse && reponse < d && d < e, "{c}");
        // Marked before and after the new password, again before the second close, and (condition 14, Argos 1) once
        // more after the record is kept: the last statement before the answer is given back, still under the lock.
        let marques: Vec<usize> = c.match_indices("marquer();").map(|(i, _)| i).collect();
        assert_eq!(marques.len(), 4);
        assert!(marques[0] < a && a < marques[1] && marques[1] < b && b < marques[2] && marques[2] < cc);
        assert!(d < marques[3] && e < marques[3], "after the record is kept");
        assert!(c.trim_end().ends_with("        marquer();\n        fait"), "{c}");
        let verrou = corps(&src, "    pub(crate) fn couper() -> CoupeFaite {\n");
        assert!(verrou.find("let _un = serie();").expect("lock") < verrou.find("let fait = couper_ici();").expect("cut"), "the whole cut under the lock");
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
        let lu = |x: &Stockage| Disque::Lu(x.clone());
        // In force and on disk.
        assert!(mot_de_passe_persiste(true, &vieux, &neuf, &lu(&vieux), &lu(&neuf)));
        // Memory and disk need not spell a storage alike: each side is compared with itself.
        assert!(mot_de_passe_persiste(true, &vieux, &neuf, &lu(&s("00XXXX")), &lu(&s("00YYYY"))));
        // No password and no file before: the new one counts.
        assert!(mot_de_passe_persiste(true, &s(""), &neuf, &Disque::Absent, &lu(&neuf)));
        // Memory only: the disk still holds the old storage, does not read after the change, or is gone.
        assert!(!mot_de_passe_persiste(true, &vieux, &neuf, &lu(&vieux), &lu(&vieux)), "disk unchanged");
        assert!(!mot_de_passe_persiste(true, &vieux, &neuf, &lu(&vieux), &Disque::Illisible), "disk unreadable");
        assert!(!mot_de_passe_persiste(true, &vieux, &neuf, &lu(&vieux), &Disque::Absent), "no file after");
        assert!(!mot_de_passe_persiste(true, &vieux, &neuf, &lu(&vieux), &lu(&s(""))), "no password on disk");
        // Read back, fail closed (Scylla's final word 3, Argos 3): a file that was there and did not read BEFORE the
        // change proves nothing, whatever it holds after; only a file that did not exist is « none before ».
        assert!(!mot_de_passe_persiste(true, &vieux, &neuf, &Disque::Illisible, &lu(&neuf)), "unreadable before");
        assert!(!mot_de_passe_persiste(true, &s(""), &neuf, &Disque::Illisible, &lu(&neuf)), "unreadable before, no password in memory");
        assert!(!mot_de_passe_persiste(true, &vieux, &neuf, &Disque::Illisible, &Disque::Illisible));
        assert!(!mot_de_passe_persiste(true, &vieux, &neuf, &Disque::Absent, &Disque::Absent));
        assert!(!mot_de_passe_persiste(true, &vieux, &neuf, &Disque::Absent, &lu(&s(""))));
        // Not taken by the service (changing the password is disabled), or memory unchanged.
        assert!(!mot_de_passe_persiste(false, &vieux, &neuf, &lu(&vieux), &lu(&neuf)));
        assert!(!mot_de_passe_persiste(true, &vieux, &vieux, &lu(&vieux), &lu(&neuf)));
        assert!(!mot_de_passe_persiste(true, &vieux, &s(""), &lu(&vieux), &lu(&neuf)));
        // One read of the file: « not found » alone is an absent file.
        use std::io::{Error, ErrorKind};
        assert_eq!(disque_lu(Err(Error::from(ErrorKind::NotFound))), Disque::Absent);
        for autre in [ErrorKind::PermissionDenied, ErrorKind::InvalidData, ErrorKind::Other, ErrorKind::TimedOut] {
            assert_eq!(disque_lu(Err(Error::from(autre))), Disque::Illisible, "{autre:?}");
        }
        assert_eq!(disque_lu(Ok("password = '00BB".to_owned())), Disque::Illisible, "does not parse");
        assert_eq!(disque_lu(Ok("password = '00BBBB'\nsalt = 'sel'\n".to_owned())), lu(&neuf));
        // The file's text.
        let fichier = "enc_id = '00abc'\npassword = '00BBBB'\nsalt = 'sel'\nkey_confirmed = true\n\n[keys_confirmed]\nrs-ny = true\n";
        assert_eq!(mot_de_passe_sur_disque(fichier), Some(neuf.clone()));
        assert_eq!(mot_de_passe_sur_disque("enc_id = \"00abc\"\n"), Some(("".to_owned(), "".to_owned())), "no password line");
        assert_eq!(mot_de_passe_sur_disque("password = '00BB"), None, "cut short");
        assert_eq!(mot_de_passe_sur_disque("password = 12\nsalt = 'sel'\n"), Some(("".to_owned(), "sel".to_owned())), "not a string");
        // By source: read before and after, around the one change, from the engine's own config file.
        let src = source(include_str!("informatech_coupure.rs"));
        let c = corps(&src, "    fn changer_mot_de_passe() -> bool {\n");
        assert!(c.contains("let sur_disque = || disque_lu(std::fs::read_to_string(Config::file()));"));
        assert!(c.contains("mot_de_passe_persiste(applique, &memoire_avant, &memoire_apres, &disque_avant, &disque_apres)"));
        assert!(!c.contains(".ok()"), "a read error is never turned into « no file »");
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
        let a = EnAttente { coupure: c.clone(), url: "https://informatech-hub.example".into(), jeton: "tok-A".into(), faite: true };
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
        // A record written before `faite` existed reads as a cut that did not go through: nothing is published for it.
        let ancien = br#"{"coupure":{"reference":"0123456789abcdef","t":1766400000,"empreinte":"717876b49cd1155c2f9dc247c7438b0ba82066a6ea71ae5a069f506bb52c7f8e"},"url":"https://informatech-hub.example","jeton":"tok-A"}"#;
        assert_eq!(lire_en_attente(ancien), Some(EnAttente { faite: false, ..a.clone() }));
        assert_eq!(lire_en_attente(&octets_en_attente(&EnAttente { faite: false, ..a.clone() })).map(|x| x.faite), Some(false));
        // The published cut names its access: removed once another token is held, kept with none or the same.
        let publie = acces_publie_de("tok-A");
        assert!(publication_perimee(Some(&publie), Some("tok-B")));
        assert!(!publication_perimee(Some(&publie), Some("tok-A")));
        assert!(!publication_perimee(Some(&publie), None));
        assert!(!publication_perimee(None, Some("tok-B")));
        // By source: the turn and the start never draw or set a password, and the drop sends nothing.
        let src = source(include_str!("informatech_coupure.rs"));
        for f in ["    pub(crate) fn tour(jeton_present: Option<&str>) {\n", "    pub(crate) fn publier_au_demarrage(jeton_present: Option<&str>) {\n", "    fn abandonner(a: &EnAttente) {\n", "    fn envoyer_et_ranger(a: &EnAttente) {\n"] {
            let c = corps(&src, f);
            assert!(!c.contains("mot_de_passe") && !c.contains("password"), "{f}");
        }
        // No mark there either, but the one at delivery (condition 15, pinned in its own test).
        for f in ["    pub(crate) fn tour(jeton_present: Option<&str>) {\n", "    pub(crate) fn publier_au_demarrage(jeton_present: Option<&str>) {\n", "    fn abandonner(a: &EnAttente) {\n"] {
            assert!(!corps(&src, f).contains("marquer()"), "{f}");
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
        assert!(corps(&src, "    fn garder(url: String, jeton: String, fait: CoupeFaite) -> EnAttente {\n").contains("let deja = en_attente().filter(|d| d.coupure.empreinte == e);"));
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
        // Option A (Scylla's final word 2, Argos 2): each of the three only for a cut this PC went through; on
        // « not cut » nothing is claimed, and what an earlier cut published is taken back.
        let garde = corps(&src, "    fn garder(url: String, jeton: String, fait: CoupeFaite) -> EnAttente {\n");
        assert!(garde.contains("let faite = fait == CoupeFaite::Coupe;"));
        assert!(garde.contains("        if a.faite {\n            publier(&a, ETAT_EN_ATTENTE);\n        } else {\n            retirer_publication();\n        }\n"), "{garde}");
        assert_eq!(garde.matches("publier(").count(), 1);
        assert!(corps(&src, "    pub(crate) fn publier_au_demarrage(jeton_present: Option<&str>) {\n").contains("if a.faite && tour_decide(&a.coupure, jeton_present, None, maintenant_s()) != Tour::Abandonner {\n                publier(&a, ETAT_EN_ATTENTE);"));
        let range = corps(&src, "    fn envoyer_et_ranger(a: &EnAttente) {\n");
        assert!(range.contains("        if let Some(d) = meme.filter(|d| d.faite) {\n            publier(&d, ETAT_LIVREE);"), "{range}");
        assert_eq!(code.matches("publier(&").count(), 3, "the cut, a start, the delivery: each under `faite`");
        assert!(corps(&src, "    fn abandonner(a: &EnAttente) {\n").contains("retirer_publication();"));
        // The record and its retry go on whatever the answer was: kept before anything is published, sent by the cut.
        assert!(garde.find("*memoire() = Some(a.clone());").expect("kept") < garde.find("if a.faite {").expect("published"));
        let coupe = corps(&src, "    fn couper_ici() -> CoupeFaite {\n");
        assert!(coupe.contains("            let attente = garder(url, jeton, fait);\n            std::thread::spawn(move || envoyer_et_ranger(&attente));"));
        // `coupureAcces` is never the engine's own fingerprint of the token (Scylla 3e7ccdd1): the first 32 hex digits
        // of SHA-256("informatech-coupure-acces:" + token). THE SHARED VECTOR, pinned in the Hub's card test too.
        assert_eq!(PREFIXE_ACCES_PUBLIE, "informatech-coupure-acces:");
        assert_eq!(acces_publie_de("tok-A"), "fd1f97749631814e99f9e654d3e7526f");
        assert_eq!(acces_publie_de("tok-B"), "8e4e17af075e8858f85e7531d225beda");
        assert_eq!(empreinte("tok-A"), "717876b49cd1155c2f9dc247c7438b0ba82066a6ea71ae5a069f506bb52c7f8e", "the internal one");
        assert!(!empreinte("tok-A").contains(&acces_publie_de("tok-A")) && !empreinte("tok-A").starts_with(&acces_publie_de("tok-A")[..8]));
        let publie = corps(&src, "    fn publier(a: &EnAttente, etat: &'static str) {\n");
        assert!(publie.contains("cle.set_value(VALEUR_ACCES, &acces_publie_de(&a.jeton))?;"));
        assert!(!publie.contains("empreinte"), "the record's fingerprint is never published");
        let rotation = source(include_str!("informatech_rotation.rs"));
        assert!(rotation.contains("crate::informatech_coupure::service::publier_au_demarrage(regarder().1.as_ref().map(|e| e.jeton.as_str()));"));
    }
    fn en_attente_de(jeton: &str) -> EnAttente {
        EnAttente { coupure: coupure(jeton), url: "https://informatech-hub.example".into(), jeton: jeton.into(), faite: false }
    }

    /// Condition 15 (Scylla 23/12, from Argos's point 3): while a cut of an access waits for the server, the login
    /// door refuses that access whatever the count says, until the record is delivered or a new opening replaces it.
    #[test]
    fn condition_15_the_door_refuses_while_a_cut_of_that_access_waits() {
        // By value: the rule knows no count at all. A record of tok-A refuses tok-A, went through on this PC or not.
        let a = en_attente_de("tok-A");
        assert!(coupure_de_cet_acces(Some(&a), "tok-A"));
        assert!(coupure_de_cet_acces(Some(&EnAttente { faite: true, ..a.clone() }), "tok-A"));
        // A new opening replaced the access: its token gets in.
        assert!(!coupure_de_cet_acces(Some(&a), "tok-B"));
        // No record: nothing to refuse with.
        assert!(!coupure_de_cet_acces(None, "tok-A"));
        // By source: memory, else the file.
        let src = source(include_str!("informatech_coupure.rs"));
        assert!(corps(&src, "    pub(crate) fn acces_coupe(jeton: &str) -> bool {\n").contains("coupure_de_cet_acces(en_attente().as_ref(), jeton)"));
        assert!(corps(&src, "    fn en_attente() -> Option<EnAttente> {\n").contains("let m = memoire().clone();\n        m.or_else(lire)"));
        // The door: its own refusal, after the token is known, with no count in it, and BEFORE the count check, which
        // stays the last check before anything lets in (Scylla 23/12). Only in that order does a login that finds the
        // record gone also meet the mark made before the record was dropped.
        let tout = source(include_str!("server/connection.rs"));
        let conn = &tout[..tout.find("#[cfg(test)]").expect("test module")];
        let porte = jusqua(conn, "async fn informatech_apres_mot_de_passe(&mut self) -> bool {", "\n    }\n");
        let jeton = porte.find("let Some((jeton, reponse)) = demande else {").expect("token");
        let compte = porte.find("if crate::informatech_coupure::coupes() != self.informatech_coupes {").expect("count");
        let refus = porte.find("        if crate::informatech_coupure::service::acces_coupe(&jeton) {\n").expect("door");
        let entre = porte.find("match entree(&reponse").expect("entry");
        assert!(jeton < refus && refus < compte && compte < entre, "{porte}");
        let branche = &porte[refus..compte];
        // Nothing but the count's own refusal stands between the count check and the entry.
        let dernier = &porte[compte..entre];
        assert_eq!(dernier.matches("return false;").count(), 1, "{dernier}");
        assert!(!dernier.contains("acces_coupe("), "{dernier}");
        assert!(branche.contains("self.send_login_error(INFORMATECH_TERMINE).await;\n            return false;"), "{branche}");
        assert!(!branche.contains("coupes()"), "whatever the count");
        assert_eq!(porte.matches("acces_coupe(").count(), 1);
        // The mark at delivery (Scylla's ruling on the limit): exactly one, only when the record dropped is still
        // this cut's, BEFORE it goes, and without the cut's lock (this holds the file lock; the cut takes `SERIE` first).
        let range = corps(&src, "    fn envoyer_et_ranger(a: &EnAttente) {\n");
        assert_eq!(range.matches("marquer();").count(), 1);
        let meme = range.find("if meme.is_some() {").expect("still this cut");
        let marque = range.find("marquer();").expect("mark");
        let oubli = range.find("*memoire() = None;").expect("dropped");
        assert!(range.find("let _f = verrou_fichier();").expect("file lock") < meme && meme < marque && marque < oubli, "{range}");
        assert!(!range.contains("serie()"), "no lock cycle");
        assert!(range.find("if !envoyer(a) {").expect("sent") < meme, "marked only once the server has it");
        // The residual is written where the door is.
        assert!(porte.contains("Residual, accepted (Scylla 23/12)"));
    }

    /// Yoda's ruling (23/12), Sanji's « Fermer » during « Coupure… »: once the service holds the request it ends the
    /// cut whatever the pipe does. The pipe is not read while the handler runs, the handler waits for the cut before
    /// it tries to answer, a dead pipe is ignored, and the cut's answer is recorded before it is given back.
    #[test]
    fn the_cut_ends_whatever_the_pipe_does() {
        let ipc = source(include_str!("ipc.rs"));
        // The service's per-connection task: one message, then the handler, awaited with nothing racing it.
        let boucle = jusqua(&ipc, "                            match stream.next().await {", "                                Ok(None) => {");
        assert!(boucle.trim_end().ends_with("handle(data, &mut stream).await;\n                                }"), "{boucle}");
        assert!(!boucle.contains("select!") && !boucle.contains("timeout("), "{boucle}");
        // The handler: the cut on a blocking thread (a started one cannot be aborted), awaited, THEN the answer.
        let poignee = jusqua(&ipc, "Data::InformatechCouper => {", "\n        }\n");
        let coupe = poignee.find("tokio::task::spawn_blocking(crate::informatech_coupure::service::couper)").expect("cut");
        let attendue = poignee.find(".await").expect("awaited");
        let reponse = poignee.find("allow_err!(stream.send(&Data::InformatechCoupeFaite(fait)).await);").expect("answer");
        assert!(coupe < attendue && attendue < reponse, "{poignee}");
        assert!(!poignee.contains("stream.next") && !poignee.contains("select!") && !poignee.contains("timeout"), "{poignee}");
        // The answer is kept by the service before `couper` gives it back: a later click reads it, pipe or no pipe.
        let src = source(include_str!("informatech_coupure.rs"));
        let c = corps(&src, "    pub(crate) fn couper() -> CoupeFaite {\n");
        assert!(c.find("let fait = couper_ici();").expect("cut") < c.find("*faites() = (n.wrapping_add(1), fait);").expect("kept"));
        assert!(c.trim_end().ends_with("*faites() = (n.wrapping_add(1), fait);\n        fait"), "{c}");
        // The cut itself reads nothing of the caller: no pipe, no stream, no field (condition 1).
        let ici = corps(&src, "    fn couper_ici() -> CoupeFaite {\n");
        assert!(!ici.contains("stream") && !ici.contains("ipc::"), "{ici}");
    }
    /// Sanji's button (5f52581b, flutter/lib/desktop/pages/informatech_arret.dart): the stop window asks with this
    /// engine's key and reads this engine's three words, each to its own state. Only `coupe` says « coupé » (Scylla's
    /// condition 1 on `sans-reponse`); anything it does not know is « not cut ».
    #[test]
    fn the_stop_window_reads_the_three_words() {
        let fenetre = source(include_str!("../flutter/lib/desktop/pages/informatech_arret.dart"));
        assert!(fenetre.contains("mot = await bind.mainGetCommon(key: 'informatech-couper-acces');"));
        assert!(source(include_str!("flutter_ffi.rs")).contains("} else if key == \"informatech-couper-acces\" {"));
        let lecture = jusqua(&fenetre, "_Etape _lireCoupure(String mot) {", "\n}\n");
        for (fait, etat) in [(CoupeFaite::Coupe, "_Etape.coupe"), (CoupeFaite::SansReponse, "_Etape.sansReponse")] {
            assert!(lecture.contains(&format!("    case '{}':\n      return {etat};", fait.mot())), "{}", fait.mot());
        }
        assert!(lecture.contains(&format!("    case '{}':\n    default:\n      return _Etape.nonCoupe;", CoupeFaite::NonCoupe.mot())), "{lecture}");
        // One word gives « coupé », and the window knows three words in all.
        assert_eq!(lecture.matches("return _Etape.coupe;").count(), 1);
        assert_eq!(lecture.matches("case '").count(), 3);
    }
}
