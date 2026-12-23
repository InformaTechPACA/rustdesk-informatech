// InformaTech C1 (I3, P4): « Arrêter l'accès permanent ? », the window the tray opens
// (`--informatech-arret`, src/tray.rs), and what it says after « Arrêter » in the same window.
//
// Look: Gon's c1-visible SPEC §1 and board 5 (Jax informatech/brand/05-digital/hub/opmd/c1-visible, frozen 21/12,
// D-243); words: Styx (Leia/revues/20261220-c1-textes-client.md §1, and « for Sanji » 1). Nothing here may change
// without them. The answer comes from the service (`informatech-arreter-permanent`, src/flutter_ffi.rs): the window
// says « arrêté » only when the stop is on disk.
//
// « Couper l'accès » when the stop could not be written (Scylla notes/20261223-c1-p4-couper-acces-decision.md, option
// A): the engine's cut (`informatech-couper-acces`, Zoro's Rust). Words: Styx 23/12; look: Gon 23/12 (board 5 reused,
// no new board); Yoda's ruling 23/12: « Fermer » stays usable while the cut runs (closing does not cancel it), both
// buttons again after a failure, no answer once the request left (15 s, or the pipe broke after the send) is its own
// case.

import 'dart:async';
import 'dart:io';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_svg/flutter_svg.dart';
import 'package:url_launcher/url_launcher.dart';
import 'package:window_manager/window_manager.dart';
import 'package:window_size/window_size.dart' as window_size;

import '../../common/informatech_identifiant.dart';
import '../../models/platform_model.dart';

part 'informatech_demande.dart';
part 'informatech_pilule.dart';

/// The tray starts the window with this argument first.
const String kInformatechArgArret = '--informatech-arret';

/// Added by the tray while a connection is open: one more paragraph (Styx 21/12).
const String kInformatechArgEnConnexion = '--informatech-en-connexion';

/// P4, SPEC §1 and §3: « Qui est connecté ? » with nobody connected, then the permanent date if one stands
/// (dd/mm/yyyy, a second argument from the tray).
const String kInformatechArgPersonne = '--informatech-personne';

/// P4, SPEC §1: « À propos et licence ».
const String kInformatechArgAPropos = '--informatech-a-propos';

/// P4, SPEC §2-3: the connected window's (`--cm`) title, never shown; the tray finds the window by it
/// (src/tray.rs `INFORMATECH_TITRE_CONNECTE`).
const String kInformatechTitreConnecte = 'InformaTech Assistance · connexion';

/// The public fork (Styx: the source of the installed version, its tag `opmd-v{x}`).
const String _depot = 'https://github.com/InformaTechPACA/rustdesk-informatech';

const String _nbsp = '\u00A0';

/// Styx's words. No-break spaces inside « » and before : ; ? ! are U+00A0 (Gon §5: the font subset has no U+202F).
class _Textes {
  static const barre = 'InformaTech Assistance';
  static const question = 'Arrêter l’accès permanent$_nbsp?';
  static const questionCorps = 'InformaTech ne pourra plus se connecter sans votre clic.';
  static const enConnexion =
      'La connexion en cours reste ouverte. Pour y mettre fin, cliquez sur «$_nbsp' 'Terminer la session$_nbsp».';
  static const garder = 'Garder';
  static const arreter = 'Arrêter';
  static const arrete = 'Accès permanent arrêté';
  // The break before « sur cet ordinateur » is Gon's (board 5).
  static const arreteIci = 'Accès permanent arrêté\nsur cet ordinateur';
  static const arreteIciCorps = 'InformaTech sera prévenu dès que la connexion Internet revient.';
  // No token to send the stop with (Styx 23/12): Internet may be up, so never the sentence above.
  static const arreteIciSansJetonCorps =
      'InformaTech en sera prévenu la prochaine fois qu’il voudra se connecter à cet ordinateur.';
  static const nonEcrit = 'L’accès permanent n’a pas pu être arrêté';
  static const nonEcritCorps =
      'InformaTech pourrait encore se connecter à cet ordinateur sans votre clic. Pour l’empêcher, coupez l’accès à distance.';
  static const fermer = 'Fermer';
  static const couper = 'Couper l’accès';
  static const coupure = 'Coupure…';
  // Styx 23/12: « coupé » is the PC step only, never « retiré chez InformaTech » (the server step may still wait).
  static const coupe = 'Accès à distance coupé sur cet ordinateur';
  static const coupeCorps = 'Personne ne peut plus s’y connecter, même après un redémarrage. InformaTech en sera prévenu.';
  static const nonCoupe = 'L’accès n’a pas pu être coupé';
  static const nonCoupeCorps = 'Appelez InformaTech au $kInformatechTel.';
  // No answer once the request left (15 s, or the pipe broke after the send): the cut may have happened (Styx, Yoda
  // 23/12).
  static const sansReponse = 'Coupure non confirmée';
  static const sansReponseCorps =
      'Appelez InformaTech au $kInformatechTel$_nbsp: il vérifiera si l’accès est bien coupé.';
  static const personne = 'Personne n’est connecté';
  static String permanent(String date) => 'Accès permanent jusqu’au $date';
  static String version(String v) => 'Version $v, modifiée par InformaTech.';
  static const base = 'Basé sur RustDesk © Purslane Tech Pte. Ltd., licence AGPL-3.0.';
  static const source = 'Code source$_nbsp:';
  static const affiliation = 'InformaTech n’est ni affilié à RustDesk ni soutenu par lui.';
}

/// Gon's §4 tokens, light (`particuliers`) and dark (`pro`). Windows's app theme decides, live.
class _Couleurs {
  final Color surface, surface2, surfaceActive, fond, trait, traitFort, traitChamp;
  final Color texte, texte2, titre, accent, focus, succes, succesFond, alerte, alerteFond;
  const _Couleurs({
    required this.surface,
    required this.surface2,
    required this.surfaceActive,
    required this.fond,
    required this.trait,
    required this.traitFort,
    required this.traitChamp,
    required this.texte,
    required this.texte2,
    required this.titre,
    required this.accent,
    required this.focus,
    required this.succes,
    required this.succesFond,
    required this.alerte,
    required this.alerteFond,
  });

  static const clair = _Couleurs(
    surface: Color(0xFFFFFFFF),
    surface2: Color(0xFFF0EEFF),
    surfaceActive: Color.fromRGBO(75, 69, 232, .10),
    fond: Color(0xFFF7F6FF),
    trait: Color(0xFFE2E0F5),
    traitFort: Color(0xFFCDCAE8),
    traitChamp: Color(0xFF827FA6),
    texte: Color(0xFF1C1B3A),
    texte2: Color(0xFF5A5880),
    titre: Color(0xFF1E1A5E),
    accent: Color(0xFF4B45E8),
    focus: Color(0xFF4B45E8),
    succes: Color(0xFF1D7A50),
    succesFond: Color(0xFFE6F4EC),
    alerte: Color(0xFF8A5300),
    alerteFond: Color(0xFFFDF1DC),
  );

  static const sombre = _Couleurs(
    surface: Color(0xFF19191B),
    surface2: Color(0xFF232325),
    surfaceActive: Color.fromRGBO(255, 255, 255, .08),
    fond: Color(0xFF141415),
    trait: Color.fromRGBO(237, 237, 237, .08),
    traitFort: Color.fromRGBO(237, 237, 237, .16),
    traitChamp: Color(0xFF727278),
    texte: Color(0xFFE8F1FF),
    texte2: Color(0xFFA1A1A6),
    titre: Color(0xFFFFFFFF),
    accent: Color(0xFF6FF3D6),
    focus: Color(0xFF6FF3D6),
    succes: Color(0xFF6FF3D6),
    succesFond: Color.fromRGBO(111, 243, 214, .12),
    alerte: Color(0xFFFFD28A),
    alerteFond: Color.fromRGBO(255, 210, 138, .12),
  );

  /// Windows's high contrast mode: Gon says drop the tokens for the system colours. Flutter does not hand those over,
  /// so plain black and white, no tinted ground (to settle with Gon if Chopper's VM shows a gap).
  static _Couleurs contraste(bool sombre) {
    final fondC = sombre ? Colors.black : Colors.white;
    final texteC = sombre ? Colors.white : Colors.black;
    return _Couleurs(
      surface: fondC,
      surface2: fondC,
      surfaceActive: fondC,
      fond: fondC,
      trait: texteC,
      traitFort: texteC,
      traitChamp: texteC,
      texte: texteC,
      texte2: texteC,
      titre: texteC,
      accent: texteC,
      focus: texteC,
      succes: texteC,
      succesFond: fondC,
      alerte: texteC,
      alerteFond: fondC,
    );
  }

  static _Couleurs de(BuildContext context) {
    final sombre = MediaQuery.platformBrightnessOf(context) == Brightness.dark;
    if (MediaQuery.highContrastOf(context)) return contraste(sombre);
    return sombre ? _Couleurs.sombre : _Couleurs.clair;
  }
}

enum _Etape { question, enCours, arrete, arreteIci, arreteIciSansJeton, nonEcrit, coupe, nonCoupe, sansReponse }

/// The service's word (src/informatech_acces.rs `ArretFait::mot`). Anything else, an empty or error answer included,
/// is « not written »: the window never says « arrêté » on a doubt.
_Etape _lire(String mot) {
  switch (mot) {
    case 'arrete':
      return _Etape.arrete;
    case 'arrete-ici':
      return _Etape.arreteIci;
    case 'arrete-ici-sans-jeton':
      return _Etape.arreteIciSansJeton;
    case 'non-ecrit':
    default:
      return _Etape.nonEcrit;
  }
}

/// The cut's word (Zoro's Rust, `CoupeFaite`): `coupe` only when the PC step is done and holds across a reboot (Scylla
/// condition 3); `sans-reponse` when the request left but no answer came back: none within 15 s, or the pipe broke
/// after the send (the Rust side decides both, cfe7c454). Anything else, an empty or error answer included, is « not
/// cut ».
_Etape _lireCoupure(String mot) {
  switch (mot) {
    case 'coupe':
      return _Etape.coupe;
    case 'sans-reponse':
      return _Etape.sansReponse;
    case 'non-coupe':
    default:
      return _Etape.nonCoupe;
  }
}

/// Gon §1: 480 wide, height from the content, centred, always on top, no resize. Runs as its own process.
Future<void> runInformatechArret(List<String> args) async {
  final enConnexion = args.contains(kInformatechArgEnConnexion);
  await windowManager.ensureInitialized();
  if (args.first == kInformatechArgPersonne || args.first == kInformatechArgAPropos) {
    final apropos = args.first == kInformatechArgAPropos;
    // A date only in the tray's own shape: anything else is not shown.
    final date = !apropos && args.length > 1 && RegExp(r'^\d{2}/\d{2}/\d{4}$').hasMatch(args[1]) ? args[1] : null;
    String version = '';
    if (apropos) {
      try {
        version = await bind.mainGetCommon(key: 'informatech-version');
      } catch (_) {}
      if (!RegExp(r'^\d+\.\d+\.\d+$').hasMatch(version)) version = '';
    }
    runApp(MaterialApp(
      debugShowCheckedModeBanner: false,
      title: _Textes.barre,
      theme: ThemeData(fontFamily: 'Poppins', fontFamilyFallback: const ['Segoe UI']),
      home: _FenetreInfo(apropos: apropos, date: date, version: version),
    ));
    await windowManager.waitUntilReadyToShow(
        const WindowOptions(
          size: Size(480, 160),
          center: true,
          alwaysOnTop: true,
          skipTaskbar: false,
          title: _Textes.barre,
          titleBarStyle: TitleBarStyle.hidden,
        ), () async {
      await windowManager.setResizable(false);
      await windowManager.setMinimizable(false);
      await windowManager.setMaximizable(false);
      await windowManager.show();
      await windowManager.focus();
    });
    return;
  }
  const options = WindowOptions(
    size: Size(480, 220),
    center: true,
    alwaysOnTop: true,
    skipTaskbar: false,
    title: _Textes.barre,
    titleBarStyle: TitleBarStyle.hidden,
  );
  runApp(_App(enConnexion: enConnexion));
  await windowManager.waitUntilReadyToShow(options, () async {
    await windowManager.setResizable(false);
    await windowManager.setMinimizable(false);
    await windowManager.setMaximizable(false);
    await windowManager.show();
    await windowManager.focus();
  });
}

class _App extends StatelessWidget {
  final bool enConnexion;
  const _App({required this.enConnexion});

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      debugShowCheckedModeBanner: false,
      title: _Textes.barre,
      theme: ThemeData(fontFamily: 'Poppins', fontFamilyFallback: const ['Segoe UI']),
      home: _Fenetre(enConnexion: enConnexion),
    );
  }
}

class _Fenetre extends StatefulWidget {
  final bool enConnexion;
  const _Fenetre({required this.enConnexion});

  @override
  State<_Fenetre> createState() => _FenetreState();
}

class _FenetreState extends State<_Fenetre> {
  final _cle = GlobalKey();
  final _garder = FocusNode(debugLabel: 'Garder');
  _Etape _etape = _Etape.question;
  Timer? _minuterie;
  bool _survol = false;
  // « Couper l'accès » is running: only that button waits (Yoda 23/12).
  bool _coupure = false;

  @override
  void initState() {
    super.initState();
    // Gon's table: focus on « Garder » at opening.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _garder.requestFocus();
      _ajusterHauteur();
    });
  }

  @override
  void dispose() {
    _minuterie?.cancel();
    _garder.dispose();
    super.dispose();
  }

  /// Height from the content, kept centred on the main screen.
  Future<void> _ajusterHauteur() async {
    final boite = _cle.currentContext?.findRenderObject() as RenderBox?;
    if (boite == null || !boite.hasSize) return;
    await windowManager.setSize(Size(480, boite.size.height));
    await windowManager.center();
  }

  void _changer(_Etape e) {
    if (!mounted) return;
    setState(() => _etape = e);
    WidgetsBinding.instance.addPostFrameCallback((_) => _ajusterHauteur());
    _armer();
  }

  /// Gon's table: « arrêté » closes after 10 s, « hors ligne » after 20 s, and waits while the pointer is on it.
  /// The question and « not written » never close by themselves.
  void _armer() {
    _minuterie?.cancel();
    final Duration? delai = switch (_etape) {
      _Etape.arrete || _Etape.coupe => const Duration(seconds: 10),
      _Etape.arreteIci || _Etape.arreteIciSansJeton => const Duration(seconds: 20),
      _ => null,
    };
    if (delai == null || _survol) return;
    _minuterie = Timer(delai, _fermer);
  }

  Future<void> _fermer() async {
    await windowManager.close();
    exit(0);
  }

  /// « Garder », Esc and the cross on the question: nothing is stopped.
  void _garderOuFermer() {
    if (_etape == _Etape.enCours) return;
    _fermer();
  }

  Future<void> _arreter() async {
    if (_etape != _Etape.question) return;
    setState(() => _etape = _Etape.enCours);
    String mot;
    try {
      // Async on purpose: the service may wait up to 15 s for the server.
      mot = await bind.mainGetCommon(key: 'informatech-arreter-permanent');
    } catch (_) {
      mot = '';
    }
    _changer(_lire(mot));
  }

  /// « Couper l'accès »: once at a time here (the service also gives a second click the first one's answer).
  Future<void> _couper() async {
    if (_coupure) return;
    setState(() => _coupure = true);
    String mot;
    try {
      // Async on purpose: the engine answers after the PC steps, at most about 15 s.
      mot = await bind.mainGetCommon(key: 'informatech-couper-acces');
    } catch (_) {
      mot = '';
    }
    if (!mounted) return;
    _coupure = false;
    _changer(_lireCoupure(mot));
    WidgetsBinding.instance.addPostFrameCallback((_) => _garder.requestFocus());
  }

  @override
  Widget build(BuildContext context) {
    final c = _Couleurs.de(context);
    final question = _etape == _Etape.question || _etape == _Etape.enCours;
    final titre = switch (_etape) {
      _Etape.question || _Etape.enCours => _Textes.question,
      _Etape.arrete => _Textes.arrete,
      _Etape.arreteIci || _Etape.arreteIciSansJeton => _Textes.arreteIci,
      _Etape.nonEcrit => _Textes.nonEcrit,
      _Etape.coupe => _Textes.coupe,
      _Etape.nonCoupe => _Textes.nonCoupe,
      _Etape.sansReponse => _Textes.sansReponse,
    };
    return Shortcuts(
      shortcuts: const {SingleActivator(LogicalKeyboardKey.escape): DismissIntent()},
      child: Actions(
        actions: {DismissIntent: CallbackAction<DismissIntent>(onInvoke: (_) {
          _garderOuFermer();
          return null;
        })},
        child: Material(
          color: Colors.transparent,
          child: MouseRegion(
            onEnter: (_) {
              _survol = true;
              _minuterie?.cancel();
            },
            onExit: (_) {
              _survol = false;
              _armer();
            },
            child: Align(
              alignment: Alignment.topCenter,
              child: Container(
                key: _cle,
                width: 480,
                decoration: BoxDecoration(
                  color: c.surface,
                  borderRadius: BorderRadius.circular(8),
                  border: Border.all(color: c.traitFort),
                ),
                clipBehavior: Clip.antiAlias,
                // Screen readers: an alert dialog, the title as its name (Gon §1).
                child: Semantics(
                  scopesRoute: true,
                  namesRoute: true,
                  explicitChildNodes: true,
                  liveRegion: !question,
                  label: titre.replaceAll('\n', ' '),
                  child: FocusTraversalGroup(
                    policy: OrderedTraversalPolicy(),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        _barre(c),
                        question ? _corpsQuestion(c, titre) : _corpsMessage(c, titre),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  /// Title bar 36 high, padding 0 13, `fond`, bottom line `trait`: app icon 16, 9, the name 12 `texte-2`, cross 15.
  Widget _barre(_Couleurs c) {
    return DragToMoveArea(
      child: Container(
        height: 36,
        padding: const EdgeInsets.symmetric(horizontal: 13),
        decoration: BoxDecoration(color: c.fond, border: Border(bottom: BorderSide(color: c.trait))),
        child: Row(
          children: [
            SvgPicture.asset('assets/informatech-assistance.svg', width: 16, height: 16),
            const SizedBox(width: 9),
            Text(_Textes.barre, style: TextStyle(fontSize: 12, color: c.texte2)),
            const Spacer(),
            // Tab order: the buttons, then the cross (Gon §1).
            FocusTraversalOrder(
              order: const NumericFocusOrder(3),
              child: _Croix(couleur: c.texte2, focus: c.focus, surAppui: _garderOuFermer),
            ),
          ],
        ),
      ),
    );
  }

  Widget _tuile(String icone, Color fond, Color trait) {
    return Container(
      width: 48,
      height: 48,
      decoration: BoxDecoration(color: fond, borderRadius: BorderRadius.circular(14)),
      alignment: Alignment.center,
      child: SvgPicture.asset(
        'assets/lucide-$icone.svg',
        width: 24,
        height: 24,
        colorFilter: ColorFilter.mode(trait, BlendMode.srcIn),
      ),
    );
  }

  TextStyle _styleTitre(_Couleurs c) =>
      TextStyle(fontSize: 20, height: 26 / 20, fontWeight: FontWeight.w600, color: c.titre);

  /// Body padding 22 26 24; tile, 14, title; first paragraph `texte` 18 under, next ones `texte-2` 12 apart; two
  /// buttons 40 high, 12 apart, 20 above.
  Widget _corpsQuestion(_Couleurs c, String titre) {
    final paragraphe = TextStyle(fontSize: 14, height: 21 / 14, color: c.texte2);
    final actif = _etape == _Etape.question;
    return Padding(
      padding: const EdgeInsets.fromLTRB(26, 22, 26, 24),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(children: [
            _tuile('unplug', c.surfaceActive, c.accent),
            const SizedBox(width: 14),
            Expanded(child: Text(titre, style: _styleTitre(c))),
          ]),
          const SizedBox(height: 18),
          Text(_Textes.questionCorps, style: paragraphe.copyWith(color: c.texte)),
          if (widget.enConnexion) ...[
            const SizedBox(height: 12),
            Text(_Textes.enConnexion, style: paragraphe),
          ],
          const SizedBox(height: 20),
          Row(children: [
            Expanded(
              child: FocusTraversalOrder(
                order: const NumericFocusOrder(1),
                child: _Bouton(
                  texte: _Textes.garder,
                  c: c,
                  focusNode: _garder,
                  surAppui: actif ? _garderOuFermer : null,
                ),
              ),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: FocusTraversalOrder(
                order: const NumericFocusOrder(2),
                child: _Bouton(texte: _Textes.arreter, c: c, surAppui: actif ? _arreter : null),
              ),
            ),
          ]),
        ],
      ),
    );
  }

  /// Messages: padding 22 26, tile beside a column (title, then its line 3 under, `texte-2`).
  Widget _corpsMessage(_Couleurs c, String titre) {
    final paragraphe = TextStyle(fontSize: 14, height: 21 / 14, color: c.texte2);
    // The access may still be open: shield, « Fermer » and « Couper l'accès », never closes by itself.
    final ouvert = _etape == _Etape.nonEcrit || _etape == _Etape.nonCoupe || _etape == _Etape.sansReponse;
    final corps = switch (_etape) {
      _Etape.arreteIci => _Textes.arreteIciCorps,
      _Etape.arreteIciSansJeton => _Textes.arreteIciSansJetonCorps,
      _Etape.nonEcrit => _Textes.nonEcritCorps,
      _Etape.coupe => _Textes.coupeCorps,
      _Etape.nonCoupe => _Textes.nonCoupeCorps,
      _Etape.sansReponse => _Textes.sansReponseCorps,
      _ => null,
    };
    return Padding(
      padding: const EdgeInsets.fromLTRB(26, 22, 26, 22),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(children: [
            ouvert
                ? _tuile('shield-alert', c.alerteFond, c.alerte)
                : _tuile('circle-check', c.succesFond, c.succes),
            const SizedBox(width: 14),
            Expanded(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(titre, style: _styleTitre(c)),
                  if (corps != null) ...[
                    const SizedBox(height: 3),
                    Text(corps, style: paragraphe),
                  ],
                ],
              ),
            ),
          ]),
          // Styx 23/12: « Fermer » · « Couper l'accès » while the access may be open; « coupé »: « Fermer » only.
          if (ouvert || _etape == _Etape.coupe) ...[
            const SizedBox(height: 20),
            Row(children: [
              Expanded(
                child: FocusTraversalOrder(
                  order: const NumericFocusOrder(1),
                  child: _Bouton(texte: _Textes.fermer, c: c, focusNode: _garder, surAppui: _fermer, autofocus: true),
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: ouvert
                    ? FocusTraversalOrder(
                        order: const NumericFocusOrder(2),
                        child: _Bouton(
                          texte: _coupure ? _Textes.coupure : _Textes.couper,
                          c: c,
                          occupe: _coupure,
                          surAppui: _coupure ? null : _couper,
                        ),
                      )
                    : const SizedBox(),
              ),
            ]),
          ],
        ],
      ),
    );
  }
}

/// P4, SPEC §1 (board 6): « Personne n'est connecté » (tile monitor-smartphone, then the permanent date if one stands)
/// and « À propos et licence » (the app icon 48, no tile; focus on the link). No button; Esc and the cross close;
/// never closes by itself.
class _FenetreInfo extends StatefulWidget {
  final bool apropos;
  final String? date;
  final String version;
  const _FenetreInfo({required this.apropos, required this.date, required this.version});

  @override
  State<_FenetreInfo> createState() => _FenetreInfoState();
}

class _FenetreInfoState extends State<_FenetreInfo> {
  final _cle = GlobalKey();
  final _lien = FocusNode(debugLabel: 'lien');
  bool _focusLien = false;

  /// The tag of this version, or the fork itself on a build without our version (a dev build).
  String get _adresse => widget.version.isEmpty ? _depot : '$_depot/tree/opmd-v${widget.version}';

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) async {
      if (widget.apropos) _lien.requestFocus();
      final boite = _cle.currentContext?.findRenderObject() as RenderBox?;
      if (boite == null || !boite.hasSize) return;
      await windowManager.setSize(Size(480, boite.size.height));
      await windowManager.center();
    });
  }

  @override
  void dispose() {
    _lien.dispose();
    super.dispose();
  }

  Future<void> _fermer() async {
    await windowManager.close();
    exit(0);
  }

  Future<void> _ouvrirLien() async {
    try {
      await launchUrl(Uri.parse(_adresse));
    } catch (_) {}
  }

  @override
  Widget build(BuildContext context) {
    final c = _Couleurs.de(context);
    final sombre = MediaQuery.platformBrightnessOf(context) == Brightness.dark;
    // Gon §4 `lien`; high contrast: the text colour.
    final lienC = MediaQuery.highContrastOf(context)
        ? c.texte
        : (sombre ? const Color(0xFF4CC9F0) : const Color(0xFF433DDB));
    final paragraphe = TextStyle(fontSize: 14, height: 21 / 14, color: c.texte2);
    final titre = widget.apropos ? _Textes.barre : _Textes.personne;
    return Shortcuts(
      shortcuts: const {SingleActivator(LogicalKeyboardKey.escape): DismissIntent()},
      child: Actions(
        actions: {DismissIntent: CallbackAction<DismissIntent>(onInvoke: (_) {
          _fermer();
          return null;
        })},
        child: Material(
          color: Colors.transparent,
          child: Align(
            alignment: Alignment.topCenter,
            child: Container(
              key: _cle,
              width: 480,
              decoration: BoxDecoration(
                color: c.surface,
                borderRadius: BorderRadius.circular(8),
                border: Border.all(color: c.traitFort),
              ),
              clipBehavior: Clip.antiAlias,
              child: Semantics(
                scopesRoute: true,
                namesRoute: true,
                explicitChildNodes: true,
                label: titre,
                child: FocusTraversalGroup(
                  policy: OrderedTraversalPolicy(),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      _barreInfo(c),
                      Padding(
                        padding: const EdgeInsets.fromLTRB(26, 22, 26, 22),
                        child: widget.apropos ? _corpsAPropos(c, paragraphe, lienC) : _corpsPersonne(c, paragraphe),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _barreInfo(_Couleurs c) {
    return DragToMoveArea(
      child: Container(
        height: 36,
        padding: const EdgeInsets.symmetric(horizontal: 13),
        decoration: BoxDecoration(color: c.fond, border: Border(bottom: BorderSide(color: c.trait))),
        child: Row(children: [
          SvgPicture.asset('assets/informatech-assistance.svg', width: 16, height: 16),
          const SizedBox(width: 9),
          Text(_Textes.barre, style: TextStyle(fontSize: 12, color: c.texte2)),
          const Spacer(),
          FocusTraversalOrder(
            order: const NumericFocusOrder(2),
            child: _Croix(couleur: c.texte2, focus: c.focus, surAppui: _fermer),
          ),
        ]),
      ),
    );
  }

  TextStyle _styleTitre(_Couleurs c) =>
      TextStyle(fontSize: 20, height: 26 / 20, fontWeight: FontWeight.w600, color: c.titre);

  Widget _corpsPersonne(_Couleurs c, TextStyle paragraphe) {
    return Row(children: [
      Container(
        width: 48,
        height: 48,
        decoration: BoxDecoration(color: c.surfaceActive, borderRadius: BorderRadius.circular(14)),
        alignment: Alignment.center,
        child: SvgPicture.asset(
          'assets/lucide-monitor-smartphone.svg',
          width: 24,
          height: 24,
          colorFilter: ColorFilter.mode(c.accent, BlendMode.srcIn),
        ),
      ),
      const SizedBox(width: 14),
      Expanded(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(_Textes.personne, style: _styleTitre(c)),
            if (widget.date != null) ...[
              const SizedBox(height: 3),
              Text(_Textes.permanent(widget.date!), style: paragraphe),
            ],
          ],
        ),
      ),
    ]);
  }

  Widget _corpsAPropos(_Couleurs c, TextStyle paragraphe, Color lienC) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(children: [
          SvgPicture.asset('assets/informatech-assistance.svg', width: 48, height: 48),
          const SizedBox(width: 14),
          Expanded(child: Text(_Textes.barre, style: _styleTitre(c))),
        ]),
        const SizedBox(height: 18),
        if (widget.version.isNotEmpty) ...[
          Text(_Textes.version(widget.version), style: paragraphe.copyWith(color: c.texte)),
          const SizedBox(height: 12),
        ],
        Text(_Textes.base, style: widget.version.isEmpty ? paragraphe.copyWith(color: c.texte) : paragraphe),
        const SizedBox(height: 12),
        Text(_Textes.source, style: paragraphe),
        FocusTraversalOrder(
          order: const NumericFocusOrder(1),
          child: Semantics(
            link: true,
            label: _adresse,
            excludeSemantics: true,
            child: FocusableActionDetector(
              focusNode: _lien,
              onShowFocusHighlight: (v) => setState(() => _focusLien = v),
              mouseCursor: SystemMouseCursors.click,
              shortcuts: const {SingleActivator(LogicalKeyboardKey.enter): ActivateIntent()},
              actions: {
                ActivateIntent: CallbackAction<ActivateIntent>(onInvoke: (_) {
                  _ouvrirLien();
                  return null;
                }),
              },
              child: GestureDetector(
                onTap: _ouvrirLien,
                child: Container(
                  decoration: BoxDecoration(
                    border: Border.all(color: _focusLien ? c.focus : Colors.transparent, width: 2),
                    borderRadius: BorderRadius.circular(4),
                  ),
                  child: Text(
                    _adresse.replaceFirst('https://', ''),
                    style: paragraphe.copyWith(color: lienC, decoration: TextDecoration.underline, decorationColor: lienC),
                  ),
                ),
              ),
            ),
          ),
        ),
        const SizedBox(height: 12),
        Text(_Textes.affiliation, style: paragraphe),
      ],
    );
  }
}

/// Gon §1: radius 8, border 1 `trait-champ`, ground `surface-2`, 14 weight 600 `titre`, the same look for both
/// buttons always; focus 2 px `focus`, 2 px away.
class _Bouton extends StatefulWidget {
  final String texte;
  final _Couleurs c;
  final FocusNode? focusNode;
  final VoidCallback? surAppui;
  final bool autofocus;

  /// Gon 23/12: the clicked button waits with a loader 14 and its words, at full opacity (the Hub's state).
  final bool occupe;
  const _Bouton({
    required this.texte,
    required this.c,
    this.focusNode,
    this.surAppui,
    this.autofocus = false,
    this.occupe = false,
  });

  @override
  State<_Bouton> createState() => _BoutonState();
}

class _BoutonState extends State<_Bouton> {
  bool _focus = false;

  @override
  Widget build(BuildContext context) {
    final c = widget.c;
    return Container(
      padding: const EdgeInsets.all(2),
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: _focus ? c.focus : Colors.transparent, width: 2),
      ),
      child: Semantics(
        button: true,
        enabled: widget.surAppui != null,
        label: widget.texte,
        excludeSemantics: true,
        child: FocusableActionDetector(
          focusNode: widget.focusNode,
          autofocus: widget.autofocus,
          enabled: widget.surAppui != null,
          onShowFocusHighlight: (v) => setState(() => _focus = v),
          mouseCursor: widget.surAppui != null ? SystemMouseCursors.click : SystemMouseCursors.basic,
          shortcuts: const {
            SingleActivator(LogicalKeyboardKey.enter): ActivateIntent(),
            SingleActivator(LogicalKeyboardKey.space): ActivateIntent(),
          },
          actions: {
            ActivateIntent: CallbackAction<ActivateIntent>(onInvoke: (_) {
              widget.surAppui?.call();
              return null;
            }),
          },
          child: GestureDetector(
            onTap: widget.surAppui,
            child: Container(
              height: 40,
              alignment: Alignment.center,
              decoration: BoxDecoration(
                color: c.surface2,
                borderRadius: BorderRadius.circular(8),
                border: Border.all(color: c.traitChamp),
              ),
              child: Row(mainAxisSize: MainAxisSize.min, children: [
                if (widget.occupe) ...[
                  // Drawn, not an asset: only Gon's fichiers/ go into the public fork, and it has no loader.
                  SizedBox(
                    width: 14,
                    height: 14,
                    child: CircularProgressIndicator(strokeWidth: 2, color: c.titre),
                  ),
                  const SizedBox(width: 8),
                ],
                Text(widget.texte, style: TextStyle(fontSize: 14, fontWeight: FontWeight.w600, color: c.titre)),
              ]),
            ),
          ),
        ),
      ),
    );
  }
}

/// The cross, 15, in the title bar: the same as Esc.
class _Croix extends StatefulWidget {
  final Color couleur, focus;
  final VoidCallback surAppui;
  const _Croix({required this.couleur, required this.focus, required this.surAppui});

  @override
  State<_Croix> createState() => _CroixState();
}

class _CroixState extends State<_Croix> {
  bool _focus = false;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      label: _Textes.fermer,
      excludeSemantics: true,
      child: FocusableActionDetector(
        onShowFocusHighlight: (v) => setState(() => _focus = v),
        mouseCursor: SystemMouseCursors.click,
        actions: {
          ActivateIntent: CallbackAction<ActivateIntent>(onInvoke: (_) {
            widget.surAppui();
            return null;
          }),
        },
        child: GestureDetector(
          onTap: widget.surAppui,
          child: Container(
            decoration: BoxDecoration(
              border: Border.all(color: _focus ? widget.focus : Colors.transparent, width: 2),
              borderRadius: BorderRadius.circular(4),
            ),
            child: SvgPicture.asset(
              'assets/lucide-x.svg',
              width: 15,
              height: 15,
              colorFilter: ColorFilter.mode(widget.couleur, BlendMode.srcIn),
            ),
          ),
        ),
      ),
    );
  }
}
