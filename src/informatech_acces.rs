//! InformaTech C1 (lot 2): what the engine decides at a login and during a connection, from the server's answer to
//! `POST /v1/acces/valide` (Arka notes/20261221-c1-lot0-v3.md, interface I1, rules R3, R5, R9, R10, R12, R18).
//!
//! Pure decisions only, compiled and tested on any host; the calls, files and windows live with their callers.
//! - The answer: 410 = withdrawn or unknown token. 200 = `{ fini, couper, session, sansClic, aRenouveler }`. Anything
//!   else (another status, 429, network error, over 5 s, over 8 KB, a body that does not parse) = no answer. No answer
//!   means NOT verified and a click: it never lets anyone in without one (R3, R9, test 7).
//! - R10: 410, `fini` or `couper` = refused at login and, during a connection, closed. A stopped agreement sets none of
//!   them (the server's rule), so a stop never closes the connection in progress (test 12).
//! - R9: in without a click only if `sansClic` is there, its `endsAt` parses, is ahead on the PC's clock and at most
//!   366 days away, and no local stop waits. One « no » = the request window.
//! - R3: verified = the server says a technician's session is open right now (`session.ouverte`); the window then shows
//!   the server's name only, filtered and cut at 40 characters. Never the name the viewer declares.
//! - R5: a refusal, X, Esc or no answer = 30 s of pause for the whole PC; the third within 10 minutes = 10 minutes.
//!   Never more than 10 minutes from now, whatever the clock or the file says; a file that cannot be read = 30 s.
//! - R12: no confirmation from the server for 30 minutes (since the last one, or since the connection started) = closed.

#![cfg_attr(not(windows), allow(dead_code))]

use crate::informatech_journal::nettoyer_au_plus;
use serde_derive::{Deserialize, Serialize};

/// R16: the call gives up after this, and that is no answer.
pub(crate) const DELAI_VALIDE_S: u64 = 5;
/// R16: an answer is read up to this size; a longer one is no answer.
pub(crate) const MAX_REPONSE: usize = 8 * 1024;
/// R3: the server's name and the declared name, on one line.
pub(crate) const MAX_NOM: usize = 40;
const JOUR_MS: i64 = 86_400_000;
/// R9: an agreement ends at most this far ahead (the server's own CHECK, sans-clic.ts DUREE_MAX_MS).
pub(crate) const SANS_CLIC_MAX_MS: i64 = 366 * JOUR_MS;
/// R12.
pub(crate) const SILENCE_MAX_S: u64 = 30 * 60;
/// R5.
pub(crate) const PAUSE_COURTE_S: u64 = 30;
pub(crate) const PAUSE_LONGUE_S: u64 = 10 * 60;
const FENETRE_REFUS_S: u64 = 10 * 60;
const REFUS_AVANT_PAUSE_LONGUE: usize = 3;
/// R5: the pause file is a few dozen bytes; anything bigger is not ours.
pub(crate) const MAX_FICHIER_PAUSES: usize = 1024;

/// The live agreement as the server sends it (sans-clic.ts `versSansClic`): ISO 8601 dates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SansClic {
    pub id: String,
    #[serde(rename = "agreedAt", default)]
    pub agreed_at: Option<String>,
    #[serde(rename = "endsAt", default)]
    pub ends_at: Option<String>,
}

#[derive(Deserialize)]
struct SessionBrute {
    #[serde(default)]
    ouverte: bool,
    #[serde(default)]
    technicien: Option<String>,
}

/// `fini` and `couper` are sent by every server since 0.7.13: a 200 without them is not an answer we know.
#[derive(Deserialize)]
struct Brute {
    fini: bool,
    couper: bool,
    #[serde(default)]
    session: Option<SessionBrute>,
    #[serde(rename = "sansClic", default)]
    sans_clic: Option<SansClic>,
    #[serde(rename = "aRenouveler", default)]
    a_renouveler: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Valide {
    pub fini: bool,
    pub couper: bool,
    /// Some = a technician's session is open right now: verified, with the server's name (maybe empty once filtered).
    pub technicien: Option<String>,
    pub sans_clic: Option<SansClic>,
    pub a_renouveler: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reponse {
    /// 410: withdrawn or unknown token.
    Retire,
    Valide(Valide),
    /// Anything else: no answer.
    Silence,
}

/// `statut` None = the call failed or took over 5 s. `corps` is what was read, at most `MAX_REPONSE + 1` bytes.
pub(crate) fn lire_reponse(statut: Option<u16>, corps: &[u8]) -> Reponse {
    match statut {
        Some(410) => Reponse::Retire,
        Some(200) if corps.len() <= MAX_REPONSE => match serde_json::from_slice::<Brute>(corps) {
            Ok(b) => Reponse::Valide(Valide {
                fini: b.fini,
                couper: b.couper,
                technicien: b.session.filter(|s| s.ouverte).map(|s| nom_affiche(s.technicien.as_deref().unwrap_or(""))),
                sans_clic: b.sans_clic,
                a_renouveler: b.a_renouveler,
            }),
            Err(_) => Reponse::Silence,
        },
        _ => Reponse::Silence,
    }
}

/// R3: one line, no control, direction or invisible character, spaces folded, 40 characters at most.
pub(crate) fn nom_affiche(s: &str) -> String {
    // A line break or a tab between two words is a space, not nothing: made one before the filter drops controls.
    let espaces: String = s.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).collect();
    let propre = nettoyer_au_plus(&espaces, usize::MAX);
    let plie = propre.split_whitespace().collect::<Vec<_>>().join(" ");
    plie.chars().take(MAX_NOM).collect()
}

/// R3: the identifier the viewer declares, digits only (spaces dropped), shown small in the not-verified window.
pub(crate) fn identifiant_affiche(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit()).take(MAX_NOM).collect()
}

fn instant_ms(t: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(t).ok().map(|d| d.timestamp_millis())
}

/// R9. `maintenant_ms`: the PC's clock.
pub(crate) fn permanent_accorde(sans_clic: Option<&SansClic>, arret_local: bool, maintenant_ms: i64) -> bool {
    if arret_local {
        return false;
    }
    let Some(fin) = sans_clic.and_then(|s| s.ends_at.as_deref()).and_then(instant_ms) else {
        return false;
    };
    fin > maintenant_ms && fin - maintenant_ms <= SANS_CLIC_MAX_MS
}

/// I2: what one answer to /valide teaches about the agreement. None = nothing (no answer: the last one known stays,
/// so the client can still stop it offline). 410, `fini` or `couper` = no agreement any more.
pub(crate) fn accord_appris(r: &Reponse) -> Option<Option<SansClic>> {
    match r {
        Reponse::Retire => Some(None),
        Reponse::Valide(v) if v.fini || v.couper => Some(None),
        Reponse::Valide(v) => Some(v.sans_clic.clone()),
        Reponse::Silence => None,
    }
}

/// P4 (Scylla fd1c7ffa, note 1): an answer to a call that started before the last stop was delivered (or carried by
/// a new opening) says nothing about the agreement now: it would show the date and « Arrêter » again until the next
/// answer. `generation_appel`: the count of such stops when the call started; `generation`: the count now.
pub(crate) fn accord_a_retenir(r: &Reponse, generation_appel: u64, generation: u64) -> Option<Option<SansClic>> {
    if generation_appel != generation {
        return None;
    }
    accord_appris(r)
}

/// P4, tray (SPEC §3, Styx): the date in « Accès permanent jusqu'au {date} », only while R9 would let a login in
/// without a click on the PC's clock and no local stop waits. The last full day: `endsAt` is midnight at the start
/// of the day after (Styx, Franky: `endsAt` − 1 ms), dd/mm/yyyy on the PC's time zone.
pub(crate) fn date_permanent(s: Option<&SansClic>, arret_local: bool, maintenant_ms: i64) -> Option<String> {
    if !permanent_accorde(s, arret_local, maintenant_ms) {
        return None;
    }
    let fin = instant_ms(s?.ends_at.as_deref()?)?;
    use chrono::TimeZone;
    chrono::Local.timestamp_millis_opt(fin - 1).single().map(|d| d.format("%d/%m/%Y").to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refus {
    Retire,
    Fini,
    Couper,
}

impl Refus {
    /// The log's word; never the token nor the server's text.
    pub(crate) fn mot(self) -> &'static str {
        match self {
            Refus::Retire => "retire",
            Refus::Fini => "fini",
            Refus::Couper => "couper",
        }
    }
}

fn refus(r: &Reponse) -> Option<Refus> {
    match r {
        Reponse::Retire => Some(Refus::Retire),
        Reponse::Valide(v) if v.fini => Some(Refus::Fini),
        Reponse::Valide(v) if v.couper => Some(Refus::Couper),
        _ => None,
    }
}

/// What a login with the right password gets, once its place is held (R4) and before any window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Entree {
    Refus(Refus),
    /// In without a click: the standing agreement passed R9 for THIS login (I4 `mode: permanent`).
    Permanent,
    /// The request window; `technicien` Some = verified (calm window, the server's name).
    Fenetre { technicien: Option<String> },
}

pub(crate) fn entree(r: &Reponse, arret_local: bool, maintenant_ms: i64) -> Entree {
    if let Some(x) = refus(r) {
        return Entree::Refus(x);
    }
    match r {
        Reponse::Valide(v) if permanent_accorde(v.sans_clic.as_ref(), arret_local, maintenant_ms) => Entree::Permanent,
        Reponse::Valide(v) => Entree::Fenetre { technicien: v.technicien.clone() },
        _ => Entree::Fenetre { technicien: None },
    }
}

/// R18: asked again on « Accepter ». No answer = the click stands.
pub(crate) fn au_clic(r: &Reponse) -> Result<(), Refus> {
    refus(r).map_or(Ok(()), Err)
}

/// What one answer does to an open connection (R10, R12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Suite {
    Fermer(Refus),
    /// The server answered: R12's clock starts again.
    Confirmee,
    Rien,
}

/// `meme_jeton`: the answer was asked with the token the engine holds now. A late answer about an older access never
/// closes the present one, nor confirms it (R12).
pub(crate) fn pendant(r: &Reponse, meme_jeton: bool) -> Suite {
    if !meme_jeton {
        return Suite::Rien;
    }
    match refus(r) {
        Some(x) => Suite::Fermer(x),
        None if matches!(r, Reponse::Valide(_)) => Suite::Confirmee,
        None => Suite::Rien,
    }
}

/// I1 (S-123): an idle service asks `/valide` every 5 minutes while the token it holds has had no 200 (a new token,
/// or the service just started), then every 15 minutes.
pub(crate) const APPEL_NOUVEAU_JETON_S: u64 = 5 * 60;
pub(crate) const APPEL_REPOS_S: u64 = 15 * 60;

/// I1: whether the idle service asks now. `confirme`: this token already had a 200. A clock moved back asks at once.
pub(crate) fn appeler_au_repos(confirme: bool, dernier_appel: Option<u64>, maintenant: u64) -> bool {
    let pas = if confirme { APPEL_REPOS_S } else { APPEL_NOUVEAU_JETON_S };
    dernier_appel.map_or(true, |t| maintenant < t || maintenant >= t.saturating_add(pas))
}

/// I1, S-123: what an answer to an idle call does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AuRepos {
    /// No answer: nothing, asked again at the next turn of the clock.
    Rien,
    /// A 200 for this token.
    Confirmee,
    /// A 200 with `aRenouveler`: a new password, never while a connection or a request window is open.
    Renouveler,
    /// 410: the access is withdrawn with the Hub closed. A new password that is not posted, then the settings erased.
    Retire,
}

pub(crate) fn au_repos(r: &Reponse) -> AuRepos {
    match r {
        Reponse::Retire => AuRepos::Retire,
        Reponse::Valide(v) if v.a_renouveler => AuRepos::Renouveler,
        Reponse::Valide(_) => AuRepos::Confirmee,
        Reponse::Silence => AuRepos::Rien,
    }
}

/// R15: a right password that ended without an open connection (refused, no answer, window lost, the server's
/// refusal after the password). Only the FIRST one counts until the rotation takes it, so later requests never push the
/// new password back. « Busy » and « pause » refusals never take the place, so they never set it. Seconds since 1970.
static DEMANDE_SANS_SUITE: std::sync::Mutex<Option<u64>> = std::sync::Mutex::new(None);

pub(crate) fn demande_sans_suite(t: u64) {
    let mut d = DEMANDE_SANS_SUITE.lock().unwrap_or_else(|e| e.into_inner());
    if d.is_none() {
        *d = Some(t);
    }
}

/// R15: taken by the rotation (it then counts as the end of a connection), or dropped once a connection is open.
pub(crate) fn prendre_demande_sans_suite() -> Option<u64> {
    DEMANDE_SANS_SUITE.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// R12. Seconds of a monotonic clock. `derniere`: the last confirmation for this connection, None if none yet.
pub(crate) fn silence_trop_long(derniere: Option<u64>, debut: u64, maintenant: u64) -> bool {
    maintenant.saturating_sub(derniere.unwrap_or(debut).max(debut)) >= SILENCE_MAX_S
}

/// R5, for the whole PC, kept in a small file of the admin-only folder. Seconds since 1970 UTC.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Pauses {
    /// Refusals of the last 10 minutes, oldest first, at most three.
    #[serde(default)]
    refus: Vec<u64>,
    #[serde(rename = "jusquA", default)]
    jusqu_a: u64,
}

impl Pauses {
    /// A file that cannot be read (missing included once the folder exists) or is not ours: the 30 s pause.
    pub(crate) fn illisible(maintenant: u64) -> Self {
        Pauses { refus: Vec::new(), jusqu_a: maintenant.saturating_add(PAUSE_COURTE_S) }
    }

    pub(crate) fn lire(octets: &[u8], maintenant: u64) -> Self {
        if octets.len() > MAX_FICHIER_PAUSES {
            return Self::illisible(maintenant);
        }
        match serde_json::from_slice::<Pauses>(octets) {
            Ok(mut p) => {
                p.ranger(maintenant);
                p
            }
            Err(_) => Self::illisible(maintenant),
        }
    }

    pub(crate) fn octets(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// Drops refusals older than 10 minutes, or dated ahead (clock moved back), keeps three at most.
    fn ranger(&mut self, maintenant: u64) {
        self.refus.retain(|&t| t <= maintenant && maintenant - t < FENETRE_REFUS_S);
        let trop = self.refus.len().saturating_sub(REFUS_AVANT_PAUSE_LONGUE);
        self.refus.drain(..trop);
    }

    /// Until when a login is refused without a window, if it is. Never more than 10 minutes from now.
    pub(crate) fn en_pause(&self, maintenant: u64) -> Option<u64> {
        let fin = self.jusqu_a.min(maintenant.saturating_add(PAUSE_LONGUE_S));
        (fin > maintenant).then_some(fin)
    }

    /// A refusal, X, Esc, no answer. Not « busy » nor « pause » refusals, nor the wait after a drop: the caller
    /// never counts those. Returns the end of the pause.
    pub(crate) fn refus(&mut self, maintenant: u64) -> u64 {
        self.ranger(maintenant);
        self.refus.push(maintenant);
        let duree = if self.refus.len() >= REFUS_AVANT_PAUSE_LONGUE { PAUSE_LONGUE_S } else { PAUSE_COURTE_S };
        self.ranger(maintenant);
        let deja = self.en_pause(maintenant).unwrap_or(0);
        self.jusqu_a = deja.max(maintenant.saturating_add(duree));
        self.jusqu_a
    }
}

/// I3: a local stop of the standing agreement, kept under `arret` in `informatech-sans-clic.json` until the server's
/// 204, or until the engine holds the token of a new opening (I8). While it is there: a click, always (R9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ArretLocal {
    /// One random number per stop, 32 lowercase hex digits: a resend with the same one does nothing more.
    pub arret: String,
    /// The PC's clock at the stop, seconds since 1970 UTC: for the registry value and the display, never to date it.
    pub t: u64,
    /// SHA-256 of the token held at the stop, hex; None if there was none. Never the token itself.
    #[serde(default)]
    pub empreinte: Option<String>,
}

/// I3: tried at once, then every 5 minutes, then at each service start.
pub(crate) const RELANCE_ARRET_S: u64 = 5 * 60;

/// I3: whether a waiting stop is sent again now. A clock moved back sends at once.
pub(crate) fn relancer_arret(dernier_envoi: Option<u64>, maintenant: u64) -> bool {
    dernier_envoi.map_or(true, |t| maintenant < t || maintenant >= t.saturating_add(RELANCE_ARRET_S))
}

/// I3: what is kept of a token to recognise a new opening.
pub(crate) fn empreinte(jeton: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(jeton.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// I3: the stop is dropped without being sent again once the engine holds another token: that new opening ended the
/// agreement and carried the stop to the server itself (I8). A stop made with no token waits for one.
pub(crate) fn arret_remplace(a: &ArretLocal, jeton: &str) -> bool {
    a.empreinte.as_deref().is_some_and(|e| e != empreinte(jeton))
}

/// I3: `POST /v1/acces/sans-clic/retirer { jeton, arret, id? }`, sent with the token held now. `id`: the agreement
/// the PC knows, for the server's journal only.
pub(crate) fn corps_retirer(jeton: &str, a: &ArretLocal, id: Option<&str>) -> serde_json::Value {
    let mut corps = serde_json::json!({ "jeton": jeton, "arret": a.arret });
    if let Some(id) = id.filter(|i| !i.is_empty()) {
        corps["id"] = serde_json::Value::from(id);
    }
    corps
}

/// I3: only the 204 removes the stop. Anything else, a 410 included, leaves it waiting.
pub(crate) fn arret_confirme(statut: Option<u16>) -> bool {
    statut == Some(204)
}

/// I3, P4: what the window says after « Arrêter » (Gon's c1-visible SPEC §1, board 5; Styx's words, Leia
/// revues/20261220-c1-textes-client.md §1 and « for Sanji » 1). `pub`: it travels in `ipc::Data`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArretFait {
    /// On disk, and the server answered 204: « Accès permanent arrêté ».
    Arrete,
    /// On disk, the server not reached: « Accès permanent arrêté sur cet ordinateur. InformaTech sera prévenu dès que
    /// la connexion Internet revient. » The local stop holds without the server (Scylla 20/12).
    ArreteIci,
    /// On disk, and the engine holds no token to send it with: it waits for the next opening (I3). Same title, Styx's
    /// body of 23/12: « InformaTech en sera prévenu la prochaine fois qu'il voudra se connecter à cet ordinateur. »
    /// (Internet may be up: never « dès que la connexion Internet revient » here.)
    ArreteIciSansJeton,
    /// Not on disk, whatever the server said, or the service could not be asked: « L'accès permanent n'a pas pu être
    /// arrêté ». « Pourrait » in its sentence stays true either way (Styx).
    NonEcrit,
}

/// I3, P4: the disk decides first. A 204 without the disk still reads « not stopped »: nothing on this PC holds the
/// stop, and Styx's « pourrait » stays true. `jeton`: the engine held a token to send the stop with.
pub(crate) fn arret_fait(ecrit: bool, livre: bool, jeton: bool) -> ArretFait {
    match (ecrit, livre, jeton) {
        (false, _, _) => ArretFait::NonEcrit,
        (true, true, _) => ArretFait::Arrete,
        (true, false, true) => ArretFait::ArreteIci,
        (true, false, false) => ArretFait::ArreteIciSansJeton,
    }
}

/// I3, P4: the word the client app gets for each outcome (`main_get_common`). The window
/// (informatech_arret.dart `_lire`) reads anything else, an empty answer included, as `non-ecrit`: it never says
/// « arrêté » on a doubt.
impl ArretFait {
    pub(crate) fn mot(self) -> &'static str {
        match self {
            ArretFait::Arrete => "arrete",
            ArretFait::ArreteIci => "arrete-ici",
            ArretFait::ArreteIciSansJeton => "arrete-ici-sans-jeton",
            ArretFait::NonEcrit => "non-ecrit",
        }
    }
}

/// I3: the stop in the file's bytes. `Err`: not a JSON object, too big, or an `arret` that is not ours; the caller
/// then counts a stop as waiting (R9: the local file only ever lowers).
pub(crate) fn lire_arret(octets: &[u8]) -> Result<Option<ArretLocal>, ()> {
    if octets.len() > MAX_FICHIER_PAUSES * 4 {
        return Err(());
    }
    let Ok(serde_json::Value::Object(m)) = serde_json::from_slice::<serde_json::Value>(octets) else {
        return Err(());
    };
    match m.get("arret") {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(v) => serde_json::from_value::<ArretLocal>(v.clone()).map(Some).map_err(|_| ()),
    }
}

/// I3: the file with this stop set, or cleared (None), every other field kept as it was (`sansClic`, I2).
pub(crate) fn avec_arret(octets: Option<&[u8]>, a: Option<&ArretLocal>) -> Vec<u8> {
    avec_champ(octets, "arret", a.map(|a| serde_json::to_value(a).unwrap_or(serde_json::Value::Null)))
}

/// I2: the file with this agreement kept, or removed (None), every other field kept as it was (`arret`, I3).
pub(crate) fn avec_sans_clic(octets: Option<&[u8]>, s: Option<&SansClic>) -> Vec<u8> {
    avec_champ(octets, "sansClic", s.map(|s| serde_json::to_value(s).unwrap_or(serde_json::Value::Null)))
}

fn avec_champ(octets: Option<&[u8]>, cle: &str, valeur: Option<serde_json::Value>) -> Vec<u8> {
    let mut m = match octets.map(serde_json::from_slice::<serde_json::Value>) {
        Some(Ok(serde_json::Value::Object(m))) => m,
        _ => serde_json::Map::new(),
    };
    match valeur {
        Some(v) => {
            m.insert(cle.into(), v);
        }
        None => {
            m.remove(cle);
        }
    }
    serde_json::to_vec(&serde_json::Value::Object(m)).unwrap_or_default()
}

/// I2: the longest field of an agreement kept on disk. The file is read up to `MAX_FICHIER_PAUSES * 4` bytes and a
/// longer one counts as « a stop waits » (R9): an agreement the server sent with an oversized field must never fill
/// it, or no stop could be written afterwards. Such an agreement is kept in memory only.
pub(crate) const MAX_CHAMP_SANS_CLIC: usize = 64;

/// I2: whether this agreement may go on disk.
pub(crate) fn sans_clic_gardable(s: &SansClic) -> bool {
    let court = |c: &Option<String>| c.as_ref().map_or(true, |c| c.len() <= MAX_CHAMP_SANS_CLIC);
    s.id.len() <= MAX_CHAMP_SANS_CLIC && court(&s.agreed_at) && court(&s.ends_at)
}

/// I2: the agreement the file holds. None: absent, or not one we read.
pub(crate) fn sans_clic_connu(octets: &[u8]) -> Option<SansClic> {
    let v = serde_json::from_slice::<serde_json::Value>(octets).ok()?;
    serde_json::from_value(v.get("sansClic")?.clone()).ok()
}

/// I2: what the file part writes, given the file's bytes (None = absent) and the agreement memory holds now.
/// None = nothing to write: already there, or a file whose stop does not read (rewriting it could only drop a stop that
/// counts as waiting, R9: the local file only ever lowers).
pub(crate) fn fichier_avec_accord(octets: Option<&[u8]>, connu: Option<&SansClic>) -> Option<Vec<u8>> {
    if octets.is_some_and(|o| lire_arret(o).is_err()) {
        return None;
    }
    let a_garder = connu.filter(|s| sans_clic_gardable(s));
    if octets.and_then(sans_clic_connu).as_ref() == a_garder {
        return None;
    }
    Some(avec_sans_clic(octets, a_garder))
}

/// I3: the agreement id the file holds (`sansClic.id`, I2), for the server's journal.
pub(crate) fn id_connu(octets: &[u8]) -> Option<String> {
    let v = serde_json::from_slice::<serde_json::Value>(octets).ok()?;
    v.get("sansClic")?.get("id")?.as_str().map(|s| nettoyer_au_plus(s, MAX_NOM))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// I2, the file part: the agreement goes on disk beside the stop, never over a stop that does not read, never
    /// with an oversized field, and only when it changed.
    #[test]
    fn i2_the_agreement_is_kept_beside_the_stop() {
        let s = SansClic { id: "a1".into(), agreed_at: Some("2026-12-01T10:00:00.000Z".into()), ends_at: Some("2027-03-10T23:00:00.000Z".into()) };
        let arret = ArretLocal { arret: "0".repeat(32), t: 1_766_000_000, empreinte: None };
        // Absent file: written with the agreement only; nothing known = nothing written.
        let neuf = fichier_avec_accord(None, Some(&s)).unwrap();
        assert_eq!(sans_clic_connu(&neuf), Some(s.clone()));
        assert_eq!(lire_arret(&neuf), Ok(None), "no stop appears");
        assert_eq!(fichier_avec_accord(None, None), None);
        // Same agreement already there: no write.
        assert_eq!(fichier_avec_accord(Some(neuf.as_slice()), Some(&s)), None);
        // A waiting stop is kept, whichever field is written.
        let avec_stop = avec_arret(Some(neuf.as_slice()), Some(&arret));
        let autre = SansClic { id: "b2".into(), ..s.clone() };
        let ecrit = fichier_avec_accord(Some(avec_stop.as_slice()), Some(&autre)).unwrap();
        assert_eq!(lire_arret(&ecrit), Ok(Some(arret.clone())));
        assert_eq!(id_connu(&ecrit).as_deref(), Some("b2"));
        // Memory empty (a stop delivered, fini, couper, 410): the copy goes, the stop stays.
        let vide = fichier_avec_accord(Some(ecrit.as_slice()), None).unwrap();
        assert_eq!(sans_clic_connu(&vide), None);
        assert_eq!(lire_arret(&vide), Ok(Some(arret.clone())));
        // R9: a file whose stop does not read is never rewritten (it counts as a stop waiting).
        let douteux: [&[u8]; 4] = [b"pas du json", b"[]", br#"{"arret":"court"}"#, br#"{"arret":{"arret":1}}"#];
        for douteux in douteux {
            assert_eq!(fichier_avec_accord(Some(douteux), Some(&s)), None, "{}", String::from_utf8_lossy(douteux));
        }
        // An oversized field stays in memory only: on disk, nothing (and an older copy goes).
        let long = SansClic { id: "x".repeat(MAX_CHAMP_SANS_CLIC + 1), ..s.clone() };
        assert!(!sans_clic_gardable(&long));
        assert_eq!(fichier_avec_accord(None, Some(&long)), None);
        let sans = fichier_avec_accord(Some(neuf.as_slice()), Some(&long)).unwrap();
        assert_eq!(sans_clic_connu(&sans), None);
        let date_longue = SansClic { ends_at: Some("9".repeat(MAX_CHAMP_SANS_CLIC + 1)), ..s.clone() };
        assert!(!sans_clic_gardable(&date_longue));
        assert!(sans_clic_gardable(&SansClic { agreed_at: None, ends_at: None, ..s.clone() }));
        // The biggest file it can write stays far under what the reader accepts.
        let max = SansClic {
            id: "i".repeat(MAX_CHAMP_SANS_CLIC),
            agreed_at: Some("a".repeat(MAX_CHAMP_SANS_CLIC)),
            ends_at: Some("e".repeat(MAX_CHAMP_SANS_CLIC)),
        };
        let gros = avec_arret(None, Some(&ArretLocal { empreinte: Some("f".repeat(64)), ..arret.clone() }));
        let plein = avec_sans_clic(Some(gros.as_slice()), Some(&max));
        assert!(plein.len() < MAX_FICHIER_PAUSES, "{} bytes, the reader takes {}", plein.len(), MAX_FICHIER_PAUSES * 4);
        // Every writer of the file holds its lock, and the agreement is written under it.
        let src = include_str!("informatech_acces.rs").replace("\r\n", "\n");
        let service = &src[src.rfind("pub(crate) mod service {").unwrap()..];
        assert_eq!(service.matches("ecrire_sans_clic(&").count(), 3, "three writers: the agreement, a stop, a stop removed");
        for f in ["fn garder_accord() {", "pub(crate) fn arreter_permanent() -> super::ArretFait {", "pub(crate) fn effacer_arret(a: &ArretLocal) {"] {
            let d = service.find(f).unwrap();
            let corps = &service[d..d + service[d..].find("\n    }\n").unwrap()];
            let verrou = corps.find("let _f = fichier();").unwrap_or_else(|| panic!("{f}: no lock"));
            assert!(verrou < corps.find("ecrire_sans_clic(&").unwrap(), "{f}: written before the lock");
            assert!(verrou < corps.find("lire_sans_clic()").unwrap(), "{f}: read before the lock");
        }
    }

    /// P4, I2: what the tray learns from each answer, and the date it shows: the last full day, never with a stop
    /// waiting, never past or over 366 days.
    #[test]
    fn informatech_p4_the_tray_date() {
        let a = SansClic { id: "a1".into(), agreed_at: None, ends_at: Some("2027-03-10T23:00:00.000Z".into()) };
        let v = |fini, couper, sans_clic| {
            Reponse::Valide(Valide { fini, couper, technicien: None, sans_clic, a_renouveler: false })
        };
        assert_eq!(accord_appris(&v(false, false, Some(a.clone()))), Some(Some(a.clone())));
        assert_eq!(accord_appris(&v(false, false, None)), Some(None));
        assert_eq!(accord_appris(&v(true, false, Some(a.clone()))), Some(None), "fini");
        assert_eq!(accord_appris(&v(false, true, Some(a.clone()))), Some(None), "couper");
        assert_eq!(accord_appris(&Reponse::Retire), Some(None));
        assert_eq!(accord_appris(&Reponse::Silence), None, "no answer keeps the last one");
        // Scylla fd1c7ffa note 1: a call that started before a delivered stop teaches nothing.
        assert_eq!(accord_a_retenir(&v(false, false, Some(a.clone())), 3, 3), Some(Some(a.clone())));
        assert_eq!(accord_a_retenir(&v(false, false, Some(a.clone())), 2, 3), None, "a stop came during the call");
        assert_eq!(accord_a_retenir(&Reponse::Retire, 2, 3), None);
        // The call takes the count before it goes out, and the stop raises it before it clears the date. rfind: the
        // definitions come after this test module, which quotes them.
        let src = include_str!("informatech_acces.rs").replace("\r\n", "\n");
        let d = src.rfind("pub(crate) async fn demander(url: &str, jeton: &str) -> Reponse {").unwrap();
        let corps = &src[d..d + src[d..].find("\n    }\n").unwrap()];
        assert!(corps.find("let generation = generation_accord();").unwrap() < corps.find(".send()").unwrap());
        assert!(corps.contains("retenir_accord(&r, generation);"));
        let e = src.rfind("pub(crate) fn effacer_arret(a: &ArretLocal) {").unwrap();
        assert!(src[e..e + 600].contains("connu.0 = connu.0.wrapping_add(1);"));

        let fin = instant_ms("2027-03-10T23:00:00.000Z").unwrap();
        let jour = |ms: i64| {
            use chrono::TimeZone;
            chrono::Local.timestamp_millis_opt(ms).single().unwrap().format("%d/%m/%Y").to_string()
        };
        let avant = fin - 30 * JOUR_MS;
        assert_eq!(date_permanent(Some(&a), false, avant), Some(jour(fin - 1)), "the last full day");
        assert_eq!(date_permanent(Some(&a), true, avant), None, "a stop waits");
        assert_eq!(date_permanent(Some(&a), false, fin), None, "over");
        assert_eq!(date_permanent(Some(&a), false, fin - SANS_CLIC_MAX_MS - 1), None, "over 366 days away");
        assert_eq!(date_permanent(None, false, avant), None);
        let sans_fin = SansClic { ends_at: None, ..a.clone() };
        assert_eq!(date_permanent(Some(&sans_fin), false, avant), None);
    }

    /// P4: the disk decides first; only a stop on disk AND delivered reads « Accès permanent arrêté ». The words are
    /// the ones informatech_arret.dart matches.
    #[test]
    fn informatech_p4_what_the_stop_window_says() {
        for jeton in [true, false] {
            assert_eq!(arret_fait(false, false, jeton), ArretFait::NonEcrit);
            assert_eq!(arret_fait(false, true, jeton), ArretFait::NonEcrit, "a 204 without the disk is not « arrêté »");
            assert_eq!(arret_fait(true, true, jeton), ArretFait::Arrete);
        }
        assert_eq!(arret_fait(true, false, true), ArretFait::ArreteIci);
        // Styx 23/12: no token to send it with = never « dès que la connexion Internet revient ».
        assert_eq!(arret_fait(true, false, false), ArretFait::ArreteIciSansJeton);
        let mots: Vec<_> = [ArretFait::Arrete, ArretFait::ArreteIci, ArretFait::ArreteIciSansJeton, ArretFait::NonEcrit]
            .iter()
            .map(|f| f.mot())
            .collect();
        assert_eq!(mots, ["arrete", "arrete-ici", "arrete-ici-sans-jeton", "non-ecrit"]);
        let fenetre = include_str!("../flutter/lib/desktop/pages/informatech_arret.dart").replace("\r\n", "\n");
        for m in &mots {
            assert!(fenetre.contains(&format!("'{m}'")), "the window reads {m}");
        }
        // The tray's argument opens that window in its own process, never as a link to the main window.
        assert!(fenetre.contains("const String kInformatechArgArret = '--informatech-arret';"));
        let lanceur = include_str!("../flutter/windows/runner/main.cpp");
        assert!(lanceur.contains(r#"{"--install", "--cm", "--informatech-arret", "--informatech-personne", "--informatech-a-propos"}"#));
        let principal = include_str!("../flutter/lib/main.dart");
        assert!(principal.contains("args.first == kInformatechArgArret"));
    }

    const MAINTENANT_MS: i64 = 1_766_400_000_000; // 22/12/2026, 10:40 UTC

    fn iso(ms: i64) -> String {
        chrono::DateTime::from_timestamp_millis(ms).unwrap().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
    }

    fn accord(fin_ms: i64) -> SansClic {
        SansClic { id: "a1".into(), agreed_at: Some(iso(MAINTENANT_MS - JOUR_MS)), ends_at: Some(iso(fin_ms)) }
    }

    fn valide(json: &str) -> Reponse {
        lire_reponse(Some(200), json.as_bytes())
    }

    #[test]
    fn the_server_answer_is_read_closed_when_in_doubt() {
        assert_eq!(lire_reponse(Some(410), b"{\"retire\":true}"), Reponse::Retire);
        assert_eq!(lire_reponse(Some(410), b""), Reponse::Retire);
        for statut in [None, Some(429), Some(500), Some(204), Some(301), Some(404), Some(401)] {
            assert_eq!(lire_reponse(statut, b"{\"fini\":false,\"couper\":false}"), Reponse::Silence, "{statut:?}");
        }
        // Not ours, or cut: no answer.
        for corps in ["", "null", "[]", "{\"fini\":false}", "{\"couper\":false}", "{\"fini\":\"non\",\"couper\":false}", "{\"fini\":false,\"couper\":false"] {
            assert_eq!(valide(corps), Reponse::Silence, "{corps}");
        }
        let gros = format!("{{\"fini\":false,\"couper\":false,\"x\":\"{}\"}}", "a".repeat(MAX_REPONSE));
        assert_eq!(valide(&gros), Reponse::Silence, "over 8 KB");
        // An older server (fields of C1 absent): an answer, not verified, no agreement.
        let Reponse::Valide(v) = valide("{\"fini\":false,\"couper\":false}") else { panic!() };
        assert_eq!((v.technicien, v.sans_clic, v.a_renouveler), (None, None, false));
    }

    #[test]
    fn verified_only_when_the_server_says_a_session_is_open() {
        let Reponse::Valide(v) = valide(r#"{"fini":false,"couper":false,"session":{"ouverte":true,"technicien":"Adrien  (InformaTech)"}}"#) else { panic!() };
        assert_eq!(v.technicien.as_deref(), Some("Adrien (InformaTech)"));
        for corps in [
            r#"{"fini":false,"couper":false,"session":null}"#,
            r#"{"fini":false,"couper":false,"session":{"ouverte":false,"technicien":"Adrien"}}"#,
            r#"{"fini":false,"couper":false,"session":{"technicien":"Adrien"}}"#,
        ] {
            let Reponse::Valide(v) = valide(corps) else { panic!("{corps}") };
            assert_eq!(v.technicien, None, "{corps}");
        }
    }

    fn arret(empreinte_de: Option<&str>) -> ArretLocal {
        ArretLocal { arret: "0123456789abcdef0123456789abcdef".into(), t: 1_766_400_000, empreinte: empreinte_de.map(empreinte) }
    }

    /// I3: the stop is kept beside `sansClic`, read back the same, and a file that is not ours counts as a stop.
    #[test]
    fn i3_the_local_stop_lives_in_the_file_beside_the_agreement() {
        let a = arret(Some("tok-A"));
        let sans = br#"{"sansClic":{"id":"a1","endsAt":"2027-01-31T23:00:00.000Z"}}"#;
        let avec = avec_arret(Some(sans), Some(&a));
        assert_eq!(lire_arret(&avec), Ok(Some(a.clone())));
        assert_eq!(id_connu(&avec).as_deref(), Some("a1"), "sansClic kept");
        let sans_arret = avec_arret(Some(&avec), None);
        assert_eq!(lire_arret(&sans_arret), Ok(None));
        assert_eq!(id_connu(&sans_arret).as_deref(), Some("a1"));
        // No file yet, or one that does not read: a fresh object with the stop only.
        assert_eq!(lire_arret(&avec_arret(None, Some(&a))), Ok(Some(a.clone())));
        assert_eq!(lire_arret(&avec_arret(Some(b"[1]"), Some(&a))), Ok(Some(a.clone())));
        assert_eq!(lire_arret(b"{}"), Ok(None));
        assert_eq!(lire_arret(br#"{"arret":null}"#), Ok(None));
        for pas_a_nous in [&b""[..], b"[]", b"null", br#"{"arret":"oui"}"#, br#"{"arret":{"arret":"x"}}"#] {
            assert_eq!(lire_arret(pas_a_nous), Err(()), "{}", String::from_utf8_lossy(pas_a_nous));
        }
        assert_eq!(lire_arret(&vec![b' '; MAX_FICHIER_PAUSES * 4 + 1]), Err(()), "too big");
        // Never the token itself on disk.
        assert!(!String::from_utf8_lossy(&avec).contains("tok-A"));
    }

    /// I3: sent with the token held now, `id` only when known; only a 204 removes it; at once, then every 5 minutes.
    #[test]
    fn i3_the_stop_is_sent_until_a_204() {
        let a = arret(Some("tok-A"));
        assert_eq!(corps_retirer("tok-B", &a, Some("a1")), serde_json::json!({"jeton":"tok-B","arret":a.arret,"id":"a1"}));
        assert_eq!(corps_retirer("tok-B", &a, None), serde_json::json!({"jeton":"tok-B","arret":a.arret}));
        assert_eq!(corps_retirer("tok-B", &a, Some("")), serde_json::json!({"jeton":"tok-B","arret":a.arret}));
        assert!(arret_confirme(Some(204)));
        for autre in [None, Some(200), Some(410), Some(404), Some(429), Some(500)] {
            assert!(!arret_confirme(autre), "{autre:?}");
        }
        assert!(relancer_arret(None, 1000), "at once, and after a start");
        assert!(!relancer_arret(Some(1000), 1000 + RELANCE_ARRET_S - 1));
        assert!(relancer_arret(Some(1000), 1000 + RELANCE_ARRET_S));
        assert!(relancer_arret(Some(1000), 999), "clock moved back");
    }

    /// I3, I8: a new opening (another token) drops the stop; the same token keeps it; a stop made with no token waits.
    #[test]
    fn i3_a_new_opening_clears_the_waiting_stop() {
        assert!(!arret_remplace(&arret(Some("tok-A")), "tok-A"));
        assert!(arret_remplace(&arret(Some("tok-A")), "tok-B"));
        assert!(!arret_remplace(&arret(None), "tok-B"));
        assert_eq!(empreinte("tok-A").len(), 64);
        assert_ne!(empreinte("tok-A"), empreinte("tok-B"));
    }

    #[test]
    fn names_are_one_short_line_without_hidden_characters() {
        assert_eq!(nom_affiche("Adri\u{202E}en\n\tB\u{200B}"), "Adrien B");
        assert_eq!(nom_affiche(&"x".repeat(100)).chars().count(), MAX_NOM);
        assert_eq!(nom_affiche("  \u{2028}  "), "");
        assert_eq!(identifiant_affiche("123 456\u{202E}789abc"), "123456789");
    }

    #[test]
    fn r9_a_live_agreement_lets_in_without_a_click() {
        let a = accord(MAINTENANT_MS + 30 * JOUR_MS);
        assert!(permanent_accorde(Some(&a), false, MAINTENANT_MS));
        assert!(permanent_accorde(Some(&accord(MAINTENANT_MS + SANS_CLIC_MAX_MS)), false, MAINTENANT_MS), "366 days exactly");
        // Every « no » is a click (test 10).
        assert!(!permanent_accorde(None, false, MAINTENANT_MS), "no agreement");
        assert!(!permanent_accorde(Some(&a), true, MAINTENANT_MS), "local stop waiting");
        assert!(!permanent_accorde(Some(&accord(MAINTENANT_MS)), false, MAINTENANT_MS), "ends now");
        assert!(!permanent_accorde(Some(&accord(MAINTENANT_MS - 1)), false, MAINTENANT_MS), "past");
        assert!(!permanent_accorde(Some(&accord(MAINTENANT_MS + SANS_CLIC_MAX_MS + 1)), false, MAINTENANT_MS), "over 366 days");
        let sans_fin = SansClic { ends_at: None, ..a.clone() };
        assert!(!permanent_accorde(Some(&sans_fin), false, MAINTENANT_MS), "endsAt absent");
        let illisible = SansClic { ends_at: Some("demain".into()), ..a.clone() };
        assert!(!permanent_accorde(Some(&illisible), false, MAINTENANT_MS), "endsAt unreadable");
        // Clock moved: ahead past the end, or back so far that the end looks over 366 days away.
        assert!(!permanent_accorde(Some(&a), false, MAINTENANT_MS + 31 * JOUR_MS), "clock ahead");
        assert!(!permanent_accorde(Some(&a), false, MAINTENANT_MS - 340 * JOUR_MS), "clock back");
    }

    #[test]
    fn the_login_decision() {
        let vivant = format!(r#"{{"fini":false,"couper":false,"sansClic":{{"id":"a1","agreedAt":"{}","endsAt":"{}"}}}}"#, iso(MAINTENANT_MS - JOUR_MS), iso(MAINTENANT_MS + JOUR_MS));
        assert_eq!(entree(&valide(&vivant), false, MAINTENANT_MS), Entree::Permanent);
        assert_eq!(entree(&valide(&vivant), true, MAINTENANT_MS), Entree::Fenetre { technicien: None });
        assert_eq!(entree(&Reponse::Retire, false, MAINTENANT_MS), Entree::Refus(Refus::Retire));
        assert_eq!(entree(&Reponse::Silence, false, MAINTENANT_MS), Entree::Fenetre { technicien: None }, "server away: not verified, a click");
        // R10 wins over an agreement and over a session.
        let fini = vivant.replacen("\"fini\":false", "\"fini\":true", 1);
        assert_eq!(entree(&valide(&fini), false, MAINTENANT_MS), Entree::Refus(Refus::Fini));
        let couper = r#"{"fini":false,"couper":true,"session":{"ouverte":true,"technicien":"Adrien"}}"#;
        assert_eq!(entree(&valide(couper), false, MAINTENANT_MS), Entree::Refus(Refus::Couper));
        let calme = r#"{"fini":false,"couper":false,"session":{"ouverte":true,"technicien":"Adrien"}}"#;
        assert_eq!(entree(&valide(calme), false, MAINTENANT_MS), Entree::Fenetre { technicien: Some("Adrien".into()) });
    }

    #[test]
    fn r18_the_click_stands_unless_the_access_ended() {
        assert_eq!(au_clic(&Reponse::Silence), Ok(()));
        assert_eq!(au_clic(&valide(r#"{"fini":false,"couper":false}"#)), Ok(()));
        assert_eq!(au_clic(&Reponse::Retire), Err(Refus::Retire), "withdrawn between the window and the click (test 32)");
        assert_eq!(au_clic(&valide(r#"{"fini":true,"couper":false}"#)), Err(Refus::Fini));
        assert_eq!(au_clic(&valide(r#"{"fini":false,"couper":true}"#)), Err(Refus::Couper));
    }

    #[test]
    fn r10_r12_during_a_connection() {
        assert_eq!(pendant(&Reponse::Retire, true), Suite::Fermer(Refus::Retire));
        assert_eq!(pendant(&Reponse::Retire, false), Suite::Rien, "a late 410 about the previous token");
        assert_eq!(pendant(&valide(r#"{"fini":false,"couper":false}"#), true), Suite::Confirmee);
        assert_eq!(pendant(&valide(r#"{"fini":false,"couper":false}"#), false), Suite::Rien);
        assert_eq!(pendant(&Reponse::Silence, true), Suite::Rien);
        // A stopped agreement sets neither: the connection goes on (test 12).
        assert_eq!(pendant(&valide(r#"{"fini":false,"couper":false,"sansClic":null}"#), true), Suite::Confirmee);
        assert!(!silence_trop_long(None, 100, 100 + SILENCE_MAX_S - 1));
        assert!(silence_trop_long(None, 100, 100 + SILENCE_MAX_S), "never confirmed: counted from the start");
        assert!(!silence_trop_long(Some(1000), 100, 1000 + SILENCE_MAX_S - 1));
        assert!(silence_trop_long(Some(1000), 100, 1000 + SILENCE_MAX_S));
        assert!(!silence_trop_long(Some(10), 100, 100 + SILENCE_MAX_S - 1), "a confirmation before the start counts from the start");
    }

    #[test]
    fn r15_the_first_request_that_led_nowhere_counts() {
        let _seul = SEUL.lock().unwrap_or_else(|e| e.into_inner());
        let _ = prendre_demande_sans_suite();
        demande_sans_suite(1000);
        demande_sans_suite(1100);
        assert_eq!(prendre_demande_sans_suite(), Some(1000), "a later request never pushes it back");
        assert_eq!(prendre_demande_sans_suite(), None);
        demande_sans_suite(1200);
        assert_eq!(prendre_demande_sans_suite(), Some(1200));
    }

    #[test]
    fn s123_idle_calls() {
        let t = 1_766_400_000u64;
        assert!(appeler_au_repos(false, None, t), "service start or new token: at once");
        assert!(!appeler_au_repos(false, Some(t), t + APPEL_NOUVEAU_JETON_S - 1));
        assert!(appeler_au_repos(false, Some(t), t + APPEL_NOUVEAU_JETON_S), "every 5 minutes until a 200");
        assert!(!appeler_au_repos(true, Some(t), t + APPEL_NOUVEAU_JETON_S), "then every 15 minutes");
        assert!(appeler_au_repos(true, Some(t), t + APPEL_REPOS_S));
        assert!(appeler_au_repos(true, Some(t), t - 1), "clock moved back");
        assert_eq!(au_repos(&Reponse::Retire), AuRepos::Retire);
        assert_eq!(au_repos(&Reponse::Silence), AuRepos::Rien);
        assert_eq!(au_repos(&valide(r#"{"fini":false,"couper":false}"#)), AuRepos::Confirmee);
        assert_eq!(au_repos(&valide(r#"{"fini":false,"couper":false,"aRenouveler":true}"#)), AuRepos::Renouveler);
    }

    #[test]
    fn r5_pauses() {
        let t = 1_766_400_000u64;
        let mut p = Pauses::default();
        assert_eq!(p.en_pause(t), None);
        assert_eq!(p.refus(t), t + PAUSE_COURTE_S);
        assert_eq!(p.en_pause(t + 29), Some(t + PAUSE_COURTE_S));
        assert_eq!(p.en_pause(t + 30), None);
        assert_eq!(p.refus(t + 60), t + 60 + PAUSE_COURTE_S);
        assert_eq!(p.refus(t + 120), t + 120 + PAUSE_LONGUE_S, "third within 10 minutes");
        // Later: the old ones age out.
        let mut q = p.clone();
        assert_eq!(q.refus(t + 120 + PAUSE_LONGUE_S), t + 120 + PAUSE_LONGUE_S + PAUSE_COURTE_S, "the refusals at t and t+60 are over 10 minutes old");
        // Three spread over more than 10 minutes: short pauses only.
        let mut r = Pauses::default();
        for i in 0..5u64 {
            assert_eq!(r.refus(t + i * 400), t + i * 400 + PAUSE_COURTE_S, "refusal {i}");
        }
    }

    #[test]
    fn r5_the_file_never_holds_more_than_ten_minutes() {
        let t = 1_766_400_000u64;
        let lointain = format!(r#"{{"refus":[],"jusquA":{}}}"#, t + 30 * 24 * 3600);
        assert_eq!(Pauses::lire(lointain.as_bytes(), t).en_pause(t), Some(t + PAUSE_LONGUE_S), "clock or file far ahead");
        let trop_long = format!("{{\"refus\":[{}0]}}", "1,".repeat(600));
        for illisible in ["", "pas du json", "{\"jusquA\":\"x\"}", trop_long.as_str()] {
            assert_eq!(Pauses::lire(illisible.as_bytes(), t).en_pause(t), Some(t + PAUSE_COURTE_S), "{}", &illisible[..illisible.len().min(20)]);
        }
        // Clock moved back: refusals dated ahead are dropped, they never stretch a pause.
        let futur = format!(r#"{{"refus":[{},{}],"jusquA":0}}"#, t + 500, t + 501);
        let mut p = Pauses::lire(futur.as_bytes(), t);
        assert_eq!(p.refus(t), t + PAUSE_COURTE_S);
        // A round trip keeps it.
        let mut q = Pauses::default();
        q.refus(t);
        q.refus(t + 1);
        assert_eq!(Pauses::lire(&q.octets(), t + 2), q);
        assert!(q.octets().len() < MAX_FICHIER_PAUSES);
    }

    /// The place is one static: its tests run one at a time.
    static SEUL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn r4_one_place_given_back_on_every_way_out() {
        let _seul = SEUL.lock().unwrap_or_else(|e| e.into_inner());
        let a = Place::prendre(1001).expect("free");
        assert!(Place::prendre(1002).is_none(), "a second login while the first holds it");
        drop(a);
        let b = Place::prendre(1002).expect("given back");
        assert_eq!(b.conn_id(), 1002);
        // A guard of another connection never frees the place it does not hold.
        drop(Place(1001, Default::default()));
        assert!(Place::prendre(1003).is_none());
        drop(b);
        assert!(Place::prendre(1003).is_some());
    }

    /// Scylla's HIGH review 1: the same connection asking again gets no second guard, so nothing can free the place
    /// under the first one.
    #[test]
    fn r4_never_two_guards_for_one_place() {
        let _seul = SEUL.lock().unwrap_or_else(|e| e.into_inner());
        let a = Place::prendre(3001).expect("free");
        assert!(Place::prendre(3001).is_none(), "the same id again");
        assert!(Place::prendre(3002).is_none(), "another connection: « déjà connecté »");
        assert!(!Place::libre());
        drop(a);
        assert!(Place::libre());
    }

    #[test]
    fn r4_test29_a_silent_connection_gives_its_place() {
        // One test owns the static place at a time: ids apart from the test above, and taken back at the end.
        let _seul = SEUL.lock().unwrap_or_else(|e| e.into_inner());
        let ancienne = Place::prendre(2001).expect("free");
        // A login in progress or a request window: never taken over.
        assert!(Place::occupant_entre().is_none());
        assert!(Place::reprendre(2002, 2001).is_none());
        ancienne.vie().marquer_entree();
        let (id, vie) = Place::occupant_entre().expect("in");
        assert_eq!(id, 2001);
        // A reply to a ping sent BEFORE the newcomer arrived is no sign of life; one sent after it is.
        let arrivee = 1_766_400_000_000u64;
        vie.reponse_au_ping(arrivee - 1);
        assert!(!vie.vivante_depuis(arrivee));
        vie.reponse_au_ping(arrivee + 900);
        assert!(vie.vivante_depuis(arrivee));
        vie.reponse_au_ping(arrivee - 5);
        assert!(vie.vivante_depuis(arrivee), "a late old answer never moves it back");
        // Silent: taken over, the old one marked before the place moves; its guard frees nothing now.
        let neuve = Place::reprendre(2002, 2001).expect("taken over");
        assert!(ancienne.vie().remplacee());
        assert!(!neuve.vie().remplacee() && !neuve.vie().entree());
        assert!(Place::reprendre(2003, 2001).is_none(), "only from the one in place");
        drop(ancienne);
        assert!(Place::prendre(2003).is_none(), "the newcomer still holds it");
        drop(neuve);
        assert!(Place::prendre(2003).is_some());
    }
}

/// R4: one at a time for the whole `--server` process. The place is taken right after the right password, BEFORE
/// the server call, and given back on every way out by dropping the guard (Argos C): two logins in those 5 s cannot
/// both pass. An open connection keeps its guard for its whole life.
///
/// R4 after a drop (Argos B, Scylla's sixth addendum): a holder that is IN (past the one door) can be taken over. The
/// newcomer with the right password waits up to `REPRISE_MAX_MS` from its own arrival; a sign of life of the holder
/// = the answer to a ping it SENT after that arrival (a reply already waiting unread is no sign). None = the holder is
/// closed: marked `remplacee` (read by its own loop and by its `on_close`, never locked then) and the place changes
/// hands. A request window or a login in progress is never taken over.
static PLACE: std::sync::Mutex<Option<(i32, std::sync::Arc<Vie>)>> = std::sync::Mutex::new(None);

/// R4: how long a newcomer waits for a sign of life of the connection in place.
pub(crate) const REPRISE_MAX_MS: u64 = 5_000;

/// R4: what a newcomer may read of the connection holding the place, and what it may set.
#[derive(Debug, Default)]
pub(crate) struct Vie {
    entree: std::sync::atomic::AtomicBool,
    /// When the last ping that got its answer was SENT, ms since 1970 UTC.
    ping_repondu_ms: std::sync::atomic::AtomicU64,
    remplacee: std::sync::atomic::AtomicBool,
}

impl Vie {
    /// The holder is past the one door (R17).
    pub(crate) fn marquer_entree(&self) {
        self.entree.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub(crate) fn entree(&self) -> bool {
        self.entree.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The answer to the ping sent at `envoye_ms` came back.
    pub(crate) fn reponse_au_ping(&self, envoye_ms: u64) {
        self.ping_repondu_ms.fetch_max(envoye_ms, std::sync::atomic::Ordering::SeqCst);
    }

    /// A sign of life counted for a newcomer that arrived at `arrivee_ms`.
    pub(crate) fn vivante_depuis(&self, arrivee_ms: u64) -> bool {
        self.ping_repondu_ms.load(std::sync::atomic::Ordering::SeqCst) >= arrivee_ms
    }

    pub(crate) fn remplacee(&self) -> bool {
        self.remplacee.load(std::sync::atomic::Ordering::SeqCst)
    }
}

#[derive(Debug)]
pub(crate) struct Place(i32, std::sync::Arc<Vie>);

impl Place {
    fn verrou() -> std::sync::MutexGuard<'static, Option<(i32, std::sync::Arc<Vie>)>> {
        PLACE.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// None whenever it is held, by this same connection too (Scylla's HIGH review 1): never two guards for one
    /// place, since dropping either frees it.
    pub(crate) fn prendre(conn_id: i32) -> Option<Place> {
        let mut p = Self::verrou();
        match p.as_ref() {
            Some(_) => None,
            None => {
                let vie = std::sync::Arc::new(Vie::default());
                *p = Some((conn_id, vie.clone()));
                Some(Place(conn_id, vie))
            }
        }
    }

    /// I1: nobody holds it: no connection, no request window, no login in progress.
    pub(crate) fn libre() -> bool {
        Self::verrou().is_none()
    }

    /// R4: the connection holding the place, only if it is IN (a request window or a login is never taken over).
    pub(crate) fn occupant_entre() -> Option<(i32, std::sync::Arc<Vie>)> {
        Self::verrou().as_ref().filter(|(_, v)| v.entree()).map(|(id, v)| (*id, v.clone()))
    }

    /// R4: the newcomer `conn_id` takes the place of `ancien`, still holding it and IN; `ancien` is marked replaced
    /// first. None = the place changed meanwhile.
    pub(crate) fn reprendre(conn_id: i32, ancien: i32) -> Option<Place> {
        let mut p = Self::verrou();
        match p.as_ref() {
            Some((id, vie)) if *id == ancien && vie.entree() => {
                vie.remplacee.store(true, std::sync::atomic::Ordering::SeqCst);
                let neuve = std::sync::Arc::new(Vie::default());
                *p = Some((conn_id, neuve.clone()));
                Some(Place(conn_id, neuve))
            }
            _ => None,
        }
    }

    pub(crate) fn conn_id(&self) -> i32 {
        self.0
    }

    pub(crate) fn vie(&self) -> &Vie {
        &self.1
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut p = Self::verrou();
        if p.as_ref().map(|(id, _)| *id) == Some(self.0) {
            *p = None;
        }
    }
}

#[cfg(windows)]
pub(crate) mod service {
    use super::*;
    use std::time::Duration;

    const FICHIER_PAUSES: &str = "informatech-pauses.json";
    const TEMPORAIRE_PAUSES: &str = "informatech-pauses.tmp";
    /// I2: the last `sansClic` and a waiting local stop (I3), in the same admin-only folder.
    const FICHIER_SANS_CLIC: &str = "informatech-sans-clic.json";
    const TEMPORAIRE_SANS_CLIC: &str = "informatech-sans-clic.tmp";
    /// I2a: the stop as the Hub reads it. P4: « Couper l'accès » publishes there too, under its own value names
    /// (informatech_coupure.rs), never `etat` nor `t`.
    pub(crate) const CLE_SANS_CLIC: &str = r"SOFTWARE\InformaTech\OPMD-sans-clic";

    /// I2, P4: the last agreement the server gave this service, with the count of stops delivered or carried since
    /// the start (Scylla fd1c7ffa, note 1). None = no answer since the start, or a stop since the last one. The file
    /// keeps a copy (`garder_accord`) for the agreement's id that a stop sends; the tray and the logins read memory
    /// only, so a copy left by an earlier start is never shown before the server answered again.
    static ACCORD: std::sync::Mutex<(u64, Option<SansClic>)> = std::sync::Mutex::new((0, None));

    fn accord() -> std::sync::MutexGuard<'static, (u64, Option<SansClic>)> {
        ACCORD.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// I2, I3: one lock for every read-modify-write of `informatech-sans-clic.json`, the stop's and the agreement's,
    /// so neither writes back an old copy of the other. Taken before `accord()`, never while holding it.
    static FICHIER: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn fichier() -> std::sync::MutexGuard<'static, ()> {
        FICHIER.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// I2: taken when a /valide call starts, given back to `retenir_accord` with its answer.
    pub(crate) fn generation_accord() -> u64 {
        accord().0
    }

    /// I2: after every answer to /valide (login, during a connection, idle, service start), unless a stop was
    /// delivered or carried while that call was out.
    pub(crate) fn retenir_accord(r: &Reponse, generation_appel: u64) {
        {
            let mut a = accord();
            if let Some(appris) = accord_a_retenir(r, generation_appel, a.0) {
                a.1 = appris;
            }
        }
        garder_accord();
    }

    /// P4 « Couper l'accès » (Scylla 9bd48435, condition 5): the cut ends the standing agreement on this PC at once.
    /// Memory forgets it and a call to /valide already out is ignored (as after a delivered stop); the file's copy
    /// follows. A waiting stop stays as it is.
    pub(crate) fn oublier_accord() {
        {
            let mut connu = accord();
            connu.0 = connu.0.wrapping_add(1);
            connu.1 = None;
        }
        garder_accord();
    }

    /// I2, the file part: the agreement memory holds NOW goes to the file, under the file's lock, so two answers
    /// landing together leave the later one. Written only when it differs (not every 15 minutes). A file not
    /// trusted, or whose stop does not read, is never rewritten (`fichier_avec_accord`).
    fn garder_accord() {
        let _f = fichier();
        let Some(lu) = lire_sans_clic() else {
            return;
        };
        let connu = accord().1.clone();
        if let Some(octets) = fichier_avec_accord(lu.as_deref(), connu.as_ref()) {
            if !ecrire_sans_clic(&octets) {
                journal("the agreement could not be kept on disk");
            }
        }
    }

    /// P4: the tray's « Accès permanent jusqu'au {date} » and its « Arrêter l'accès permanent ». The stop file is read
    /// each time (R9: anything unreadable = a stop waits = nothing to show).
    pub(crate) fn date_permanent_ici() -> Option<String> {
        let connu = accord().1.clone();
        date_permanent(connu.as_ref(), arret_local_en_attente(), maintenant_ms())
    }

    pub(crate) fn maintenant_s() -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
    }

    pub(crate) fn maintenant_ms() -> i64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
    }

    /// Fixed event names only: never the token, the address or a peer's text.
    pub(crate) fn journal(evenement: &'static str) {
        hbb_common::log::warn!("informatech acces: {evenement}");
    }

    /// I1, R16: the rotation's client rules (https only, certificates checked against Windows' store, no redirect,
    /// never the insecure fallback), 5 s for the whole call, the answer read up to 8 KB. Always `visible: true`.
    pub(crate) async fn demander(url: &str, jeton: &str) -> Reponse {
        let generation = generation_accord();
        let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_secs(DELAI_VALIDE_S))
            .redirect(reqwest::redirect::Policy::none())
            .https_only(true)
            .build()
        else {
            return Reponse::Silence;
        };
        let corps = serde_json::json!({ "jeton": jeton, "visible": true });
        let Ok(mut r) = client.post(format!("{url}/v1/acces/valide")).json(&corps).send().await else {
            return Reponse::Silence;
        };
        let statut = r.status().as_u16();
        let mut lu: Vec<u8> = Vec::new();
        loop {
            match r.chunk().await {
                Ok(Some(morceau)) => {
                    lu.extend_from_slice(&morceau);
                    if lu.len() > MAX_REPONSE {
                        break;
                    }
                }
                Ok(None) => break,
                Err(_) if statut == 410 => break,
                Err(_) => return Reponse::Silence,
            }
        }
        let r = lire_reponse(Some(statut), &lu);
        retenir_accord(&r, generation);
        r
    }

    /// I1 with the token on this PC: none, or not trusted = refused, no window.
    pub(crate) async fn demander_pour_ce_pc() -> Option<(String, Reponse)> {
        let (url, jeton) = crate::informatech_rotation::acces()?;
        let r = demander(&url, &jeton).await;
        Some((jeton, r))
    }

    /// R5: the pauses of the whole PC. No file yet = no pause; a folder or file that is not trusted, or a file that
    /// does not read = the 30 s pause.
    pub(crate) fn pauses() -> Pauses {
        use crate::informatech_journal::Niveau;
        let t = maintenant_s();
        let Some(d) = crate::informatech_rotation::dossier_fiable() else {
            return Pauses::illisible(t);
        };
        let p = d.join(FICHIER_PAUSES);
        match crate::informatech_rotation::niveau(&p) {
            Niveau::Absent => Pauses::default(),
            Niveau::Fiable => match std::fs::read(&p) {
                Ok(o) => Pauses::lire(&o, t),
                Err(_) => Pauses::illisible(t),
            },
            Niveau::Douteux => Pauses::illisible(t),
        }
    }

    /// R5: written to a brand-new temporary file of the trusted folder, then renamed over the old one. Nothing else is
    /// touched; the only file ever removed is this module's own temporary file. A failure is logged, never retried.
    pub(crate) fn ecrire_pauses(p: &Pauses) {
        use crate::informatech_journal::Niveau;
        let ecrit = (|| -> Option<()> {
            let d = crate::informatech_rotation::dossier_fiable()?;
            let tmp = d.join(TEMPORAIRE_PAUSES);
            match std::fs::symlink_metadata(&tmp) {
                Ok(m) if m.is_file() => std::fs::remove_file(&tmp).ok()?,
                Ok(_) => return None,
                Err(_) => {}
            }
            let cible = d.join(FICHIER_PAUSES);
            if crate::informatech_rotation::niveau(&cible) == Niveau::Douteux {
                return None;
            }
            crate::informatech_rotation::ecrire_neuf(&tmp, &p.octets()).ok()?;
            std::fs::rename(&tmp, &cible).ok()
        })();
        if ecrit.is_none() {
            journal("the pauses could not be written");
        }
    }

    /// I3, R9: whether a stop of the standing agreement waits on this PC. The local file only ever lowers: no stop
    /// is believed only when the file is absent, or reads as ours with no `arret`. Anything else (not trusted,
    /// unreadable, a stop) = a stop waits = a click.
    pub(crate) fn arret_local_en_attente() -> bool {
        !matches!(etat_arret(), Some(None))
    }

    /// I3: the stop waiting in the file. None = cannot tell (folder or file not trusted, unreadable); Some(None) = none.
    pub(crate) fn etat_arret() -> Option<Option<ArretLocal>> {
        match lire_sans_clic()? {
            None => Some(None),
            Some(o) => lire_arret(&o).ok(),
        }
    }

    /// I2, I3: the file's bytes. None = not trusted or unreadable; Some(None) = absent.
    fn lire_sans_clic() -> Option<Option<Vec<u8>>> {
        use crate::informatech_journal::Niveau;
        let d = crate::informatech_rotation::dossier_fiable()?;
        let p = d.join(FICHIER_SANS_CLIC);
        match crate::informatech_rotation::niveau(&p) {
            Niveau::Absent => Some(None),
            Niveau::Fiable => std::fs::read(&p).ok().filter(|o| o.len() <= MAX_FICHIER_PAUSES * 4).map(Some),
            Niveau::Douteux => None,
        }
    }

    /// I2, I3: written as the pauses are, to a brand-new temporary file of the trusted folder, then renamed over the
    /// old one. False = not written (the caller says so; never retried here).
    fn ecrire_sans_clic(octets: &[u8]) -> bool {
        use crate::informatech_journal::Niveau;
        let ecrit = (|| -> Option<()> {
            let d = crate::informatech_rotation::dossier_fiable()?;
            let tmp = d.join(TEMPORAIRE_SANS_CLIC);
            match std::fs::symlink_metadata(&tmp) {
                Ok(m) if m.is_file() => std::fs::remove_file(&tmp).ok()?,
                Ok(_) => return None,
                Err(_) => {}
            }
            let cible = d.join(FICHIER_SANS_CLIC);
            if crate::informatech_rotation::niveau(&cible) == Niveau::Douteux {
                return None;
            }
            crate::informatech_rotation::ecrire_neuf(&tmp, octets).ok()?;
            std::fs::rename(&tmp, &cible).ok()
        })();
        ecrit.is_some()
    }

    /// I2a: `HKLM\SOFTWARE\InformaTech\OPMD-sans-clic`, 64-bit view (this service is 64-bit), written by this SYSTEM
    /// service only, inherited rights (users read). A waiting stop: `etat` = `en-attente`, `t` = the time of the stop
    /// (REG_QWORD). Nothing waiting: `etat` = `rien`, no `t`. Nothing else in the key.
    pub(crate) fn publier_arret(attente: Option<&ArretLocal>) {
        use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
        let ecrit = RegKey::predef(HKEY_LOCAL_MACHINE).create_subkey(CLE_SANS_CLIC).and_then(|(cle, _)| match attente {
            Some(a) => {
                cle.set_value("etat", &"en-attente")?;
                cle.set_value("t", &a.t)
            }
            None => {
                cle.set_value("etat", &"rien")?;
                match cle.delete_value("t") {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                    r => r,
                }
            }
        });
        if ecrit.is_err() {
            journal("the local stop's registry value could not be written");
        }
    }

    /// I2a: at each service start, what the file says, so « nothing waiting » is only ever published by this service
    /// since its start. A file it cannot read publishes nothing: the key stays as it was (a stop is never lost).
    pub(crate) fn publier_arret_au_demarrage() {
        if let Some(a) = etat_arret() {
            publier_arret(a.as_ref());
        }
    }

    /// I3, « Arrêter l'accès permanent »: the stop on disk first, then the registry value, then sent at once and
    /// waited for (5 s at most, the call's own limit), so the window can tell « arrêté » from « arrêté sur cet
    /// ordinateur ». A stop already waiting is kept with its own number and sent again. Not on disk: the window says
    /// so and offers « Couper l'accès »; it is still sent, since it can only lower. Blocking: never call it on an
    /// async task (the IPC handler runs it with `spawn_blocking`).
    pub(crate) fn arreter_permanent() -> super::ArretFait {
        let acces = crate::informatech_rotation::acces();
        // Read and written under the file's lock (I2): an answer to /valide landing now cannot write back the file
        // without this stop.
        let (lu, a, ecrit) = {
            let _f = fichier();
            let lu = lire_sans_clic();
            let deja = lu.as_ref().and_then(|o| o.as_deref()).and_then(|o| lire_arret(o).ok().flatten());
            let a = deja.unwrap_or_else(|| ArretLocal {
                arret: nouveau_numero(),
                t: maintenant_s(),
                empreinte: acces.as_ref().map(|(_, j)| empreinte(j)),
            });
            // A file that is not trusted is never rewritten: the stop then lives in memory only, for this one send.
            let ecrit = match &lu {
                Some(o) => ecrire_sans_clic(&avec_arret(o.as_deref(), Some(&a))),
                None => false,
            };
            (lu, a, ecrit)
        };
        if !ecrit {
            journal("the local stop could not be written");
        }
        publier_arret(Some(&a));
        // The agreement's id for the server's journal: the file's copy, else memory's (a file not trusted).
        let id = lu
            .flatten()
            .and_then(|o| id_connu(&o))
            .or_else(|| accord().1.as_ref().map(|s| nettoyer_au_plus(&s.id, MAX_NOM)));
        // No token yet: the stop waits for one (tour_arret), and the window says « sur cet ordinateur ».
        let livre = match &acces {
            Some((url, jeton)) => envoyer_arret_bloquant(url, jeton, &a, id.as_deref()),
            None => false,
        };
        if livre {
            effacer_arret(&a);
        }
        super::arret_fait(ecrit, livre, acces.is_some())
    }

    /// I3: the stop is removed from the file only if it is still this one, then « nothing waiting » is published.
    pub(crate) fn effacer_arret(a: &ArretLocal) {
        // Called only once the stop was delivered (204) or a new opening carried it: either way the agreement is
        // over, so the tray stops showing it now, not at the next /valide; a call already out is ignored.
        {
            let mut connu = accord();
            connu.0 = connu.0.wrapping_add(1);
            connu.1 = None;
        }
        let publier = {
            let _f = fichier();
            match lire_sans_clic() {
                None => {
                    journal("the local stop could not be removed: file not trusted");
                    false
                }
                Some(lu) => match lu.as_deref().map(lire_arret) {
                    // The agreement's copy goes with it (I2): it is over.
                    Some(Ok(Some(ici))) if ici == *a => {
                        let sans_arret = avec_arret(lu.as_deref(), None);
                        let ok = ecrire_sans_clic(&avec_sans_clic(Some(sans_arret.as_slice()), None));
                        if !ok {
                            journal("the local stop could not be removed");
                        }
                        ok
                    }
                    // Already gone (absent file or no stop): only the registry value is brought in line.
                    None | Some(Ok(None)) => true,
                    // Another stop, or a file that does not read: left as it is.
                    _ => false,
                },
            }
        };
        if publier {
            publier_arret(None);
        }
        // The file's copy of the agreement follows memory (None now), whatever happened to the stop above.
        garder_accord();
    }

    /// I3: the rotation's client rules (https only, Windows' certificates, no redirect), 5 s for the whole call. True
    /// only on the 204.
    pub(crate) async fn envoyer_arret(url: &str, jeton: &str, a: &ArretLocal, id: Option<&str>) -> bool {
        let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_secs(DELAI_VALIDE_S))
            .redirect(reqwest::redirect::Policy::none())
            .https_only(true)
            .build()
        else {
            return false;
        };
        let r = client.post(format!("{url}/v1/acces/sans-clic/retirer")).json(&corps_retirer(jeton, a, id)).send().await;
        let confirme = arret_confirme(r.ok().map(|r| r.status().as_u16()));
        journal(if confirme { "local stop delivered (204)" } else { "local stop not delivered yet" });
        confirme
    }

    pub(crate) fn envoyer_arret_bloquant(url: &str, jeton: &str, a: &ArretLocal, id: Option<&str>) -> bool {
        match hbb_common::tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(rt) => rt.block_on(envoyer_arret(url, jeton, a, id)),
            Err(_) => false,
        }
    }

    /// I3: one turn of the service's clock, with the token it holds now. A stop made under another token is dropped
    /// (the new opening carried it, I8); otherwise it is sent again every 5 minutes, and at once after a start.
    pub(crate) fn tour_arret(jeton: &str, url: &str, dernier_envoi: &mut Option<u64>) {
        let Some(Some(a)) = etat_arret() else {
            return;
        };
        if arret_remplace(&a, jeton) {
            journal("a new opening cleared the waiting local stop");
            effacer_arret(&a);
            return;
        }
        let t = maintenant_s();
        if !relancer_arret(*dernier_envoi, t) {
            return;
        }
        *dernier_envoi = Some(t);
        let id = lire_sans_clic().flatten().and_then(|o| id_connu(&o));
        if envoyer_arret_bloquant(url, jeton, &a, id.as_deref()) {
            effacer_arret(&a);
        }
    }

    /// I3: one random number per stop, 16 bytes in hex.
    fn nouveau_numero() -> String {
        use hbb_common::rand::{rngs::OsRng, RngCore};
        let mut b = [0u8; 16];
        OsRng.fill_bytes(&mut b);
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    /// R5: one more refusal (X, Esc, no answer, « Refuser »). Returns the end of the pause.
    pub(crate) fn compter_refus() -> u64 {
        let mut p = pauses();
        let fin = p.refus(maintenant_s());
        ecrire_pauses(&p);
        fin
    }
}
