// InformaTech C1 (P4, SPEC §1): the connection request window and, after « Refuser », the refusal message in the
// same window, same place. The `--cm` (server_page.dart) shows it instead of upstream's card while a request is open.
//
// Look: Gon's c1-visible SPEC §1, boards 1 and 4 (Jax informatech/brand/05-digital/hub/opmd/c1-visible, frozen 21/12,
// D-243). Words: Styx (Leia/revues/20261220-c1-textes-client.md, « 21/12, after Scylla's conditions », which wins over
// his §1). Verified or not comes from the engine only (ui_cm_interface `informatech_verifiee`), never from the name.
// Nothing here may change without them.

part of 'informatech_arret.dart';

/// Styx's {tel}: a constant of the fork's build, the number of the Hub's Assistance page (Yoda 23/12). No-break spaces:
/// it never splits across two lines (Gon's boards).
const String kInformatechTel = '06\u00A080\u00A051\u00A033\u00A042';

/// U+2060 WORD JOINER after the hyphen: « vous-même » never splits there (Gon §1). Zero width, no glyph needed.
const String _vousMeme = 'vous-\u2060même';

class _TextesDemande {
  static const titreVerifiee = 'InformaTech demande à se connecter';
  static const suiteVerifiee = ' veut voir votre écran et prendre la main sur cet ordinateur.';
  static const doute = 'N’acceptez que si vous attendez cette aide. En cas de doute, refusez et appelez InformaTech au '
      '$kInformatechTel.';
  // Gon §1: the title breaks before « non vérifiée ».
  static const titreNonVerifiee = 'Demande de connexion\nnon vérifiée';
  static const nonVerifiee = 'Nous n’avons pas pu vérifier que cette demande vient d’InformaTech. ';
  static const dansLeDoute = 'Dans le doute, refusez.';
  static const attendiez =
      'Vous attendiez notre aide$_nbsp? Avant d’accepter, appelez $_vousMeme InformaTech au $kInformatechTel.';
  static String nomAnnonce(String nom) => 'Nom annoncé$_nbsp: «$_nbsp$nom$_nbsp»';
  static const identifiantAnnonce = 'Identifiant annoncé$_nbsp: ';
  static const refuser = 'Refuser';
  static const accepter = 'Accepter';
  static const refusee = 'Connexion refusée';
  static const refuseeVerifiee = 'InformaTech ne voit pas votre écran.';
  static const refuseeNonVerifiee = 'Cette personne ne voit pas votre écran.';
}

/// Gon §1: keys and clicks are ignored for the first 500 ms, again each time the window comes back to the front, so
/// typing under way never answers it.
const Duration kInformatechDemandeSourde = Duration(milliseconds: 500);

/// Scylla 23/12 (Argos's note, consent): a re-show that Windows keeps out of the foreground fires no focus event, and
/// upstream shows the `--cm` again by its opacity (no show event either). So `showCmWindow` (main.dart) calls
/// [informatechDemandeVaSeMontrer] BEFORE the window becomes visible, and the request is deaf from that moment.
final ValueNotifier<int> informatechDemandeMontree = ValueNotifier<int>(0);
void informatechDemandeVaSeMontrer() => informatechDemandeMontree.value++;

/// Gon's table: the refusal message closes by itself after 10 s, and waits while the pointer is on it.
const Duration kInformatechRefusDuree = Duration(seconds: 10);

/// The request (`refus` false) or the refusal message (`refus` true). `cle` names the request (the connection's id):
/// a new request in the same window starts its 500 ms and its focus again.
class InformatechDemande extends StatefulWidget {
  final int? cle;
  final bool verifiee;
  final bool refus;

  /// Verified: the server's name. Not verified: the declared name, already filtered by the service.
  final String nom;

  /// Not verified only: the declared id.
  final String identifiant;
  final VoidCallback surRefuser, surAccepter, surFinRefus;

  const InformatechDemande({
    Key? key,
    required this.cle,
    required this.verifiee,
    required this.refus,
    required this.nom,
    required this.identifiant,
    required this.surRefuser,
    required this.surAccepter,
    required this.surFinRefus,
  }) : super(key: key);

  @override
  State<InformatechDemande> createState() => _InformatechDemandeState();
}

class _InformatechDemandeState extends State<InformatechDemande> with WindowListener {
  final _cle = GlobalKey();
  final _refuser = FocusNode(debugLabel: 'Refuser');
  bool _sourde = true;
  Timer? _ecoute;
  Timer? _minuterie;
  bool _survol = false;

  @override
  void initState() {
    super.initState();
    windowManager.addListener(this);
    informatechDemandeMontree.addListener(_surMontree);
    _rendreSourde();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      // Gon's table: focus on « Refuser » at opening.
      _refuser.requestFocus();
      _placer();
    });
  }

  @override
  void didUpdateWidget(InformatechDemande ancien) {
    super.didUpdateWidget(ancien);
    if (widget.refus && !ancien.refus) _armer();
    if (!widget.refus && (ancien.refus || widget.cle != ancien.cle)) {
      _minuterie?.cancel();
      _rendreSourde();
      WidgetsBinding.instance.addPostFrameCallback((_) => _refuser.requestFocus());
    }
    WidgetsBinding.instance.addPostFrameCallback((_) => _placer());
  }

  @override
  void dispose() {
    windowManager.removeListener(this);
    informatechDemandeMontree.removeListener(_surMontree);
    _ecoute?.cancel();
    _minuterie?.cancel();
    _refuser.dispose();
    super.dispose();
  }

  /// Back at the front: deaf again for 500 ms, and back in its place (upstream's `showCmWindow` may have moved it).
  @override
  void onWindowFocus() {
    if (!widget.refus) _rendreSourde();
    _placer();
  }

  /// Every other way back on screen makes it deaf again too (Scylla 23/12): restored from the taskbar, shown again
  /// (the plugin's `show` comes only through [onWindowEvent]), and about to be shown by `showCmWindow` ([_surMontree]).
  @override
  void onWindowRestore() {
    if (!widget.refus) _rendreSourde();
  }

  @override
  void onWindowEvent(String eventName) {
    if (eventName == 'show' && !widget.refus) _rendreSourde();
  }

  void _surMontree() {
    if (!widget.refus) _rendreSourde();
  }

  void _rendreSourde() {
    _ecoute?.cancel();
    _sourde = true;
    _ecoute = Timer(kInformatechDemandeSourde, () => _sourde = false);
  }

  /// Gon §1: 480 wide, height from the content, centred on the main screen, always on top.
  Future<void> _placer() async {
    final boite = _cle.currentContext?.findRenderObject() as RenderBox?;
    if (boite == null || !boite.hasSize) return;
    final taille = Size(480, boite.size.height);
    if (await windowManager.getSize() != taille) {
      await windowManager.setSize(taille);
      await windowManager.center();
    }
    await windowManager.setAlwaysOnTop(true);
  }

  void _armer() {
    _minuterie?.cancel();
    if (!widget.refus || _survol) return;
    _minuterie = Timer(kInformatechRefusDuree, widget.surFinRefus);
  }

  void _surRefuser() {
    if (_sourde || widget.refus) return;
    widget.surRefuser();
  }

  void _surAccepter() {
    if (_sourde || widget.refus) return;
    widget.surAccepter();
  }

  /// Esc and the cross: « Refuser » on the request (Gon's table), close on the message.
  void _fermer() {
    if (widget.refus) {
      _minuterie?.cancel();
      widget.surFinRefus();
    } else {
      _surRefuser();
    }
  }

  @override
  Widget build(BuildContext context) {
    final c = _Couleurs.de(context);
    final titre = widget.refus
        ? _TextesDemande.refusee
        : (widget.verifiee ? _TextesDemande.titreVerifiee : _TextesDemande.titreNonVerifiee);
    return DefaultTextStyle.merge(
      style: const TextStyle(fontFamily: 'Poppins', fontFamilyFallback: ['Segoe UI']),
      child: Shortcuts(
        shortcuts: const {SingleActivator(LogicalKeyboardKey.escape): DismissIntent()},
        child: Actions(
          actions: {
            DismissIntent: CallbackAction<DismissIntent>(onInvoke: (_) {
              _fermer();
              return null;
            })
          },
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
                    liveRegion: true,
                    label: titre.replaceAll('\n', ' '),
                    child: FocusTraversalGroup(
                      policy: OrderedTraversalPolicy(),
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          _barre(c),
                          widget.refus ? _corpsRefus(c) : _corpsDemande(c, titre),
                        ],
                      ),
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
        child: Row(children: [
          SvgPicture.asset('assets/informatech-assistance.svg', width: 16, height: 16),
          const SizedBox(width: 9),
          Text(_Textes.barre, style: TextStyle(fontSize: 12, color: c.texte2)),
          const Spacer(),
          // Tab order: the buttons, then the cross (Gon §1).
          FocusTraversalOrder(
            order: const NumericFocusOrder(3),
            child: _Croix(couleur: c.texte2, focus: c.focus, surAppui: _fermer),
          ),
        ]),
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

  /// Body padding 22 26 24; tile, 14, title; first paragraph `texte` 18 under, the next `texte-2` 12 apart; not
  /// verified: 12, a line `trait`, 12, two lines 13/21; then 20 and the two buttons, the same look always.
  Widget _corpsDemande(_Couleurs c, String titre) {
    final paragraphe = TextStyle(fontSize: 14, height: 21 / 14, color: c.texte2);
    final gras = TextStyle(fontWeight: FontWeight.w600, color: c.titre);
    final v = widget.verifiee;
    return Padding(
      padding: const EdgeInsets.fromLTRB(26, 22, 26, 24),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(children: [
            v
                ? _tuile('monitor-smartphone', c.surfaceActive, c.accent)
                : _tuile('shield-alert', c.alerteFond, c.alerte),
            const SizedBox(width: 14),
            Expanded(child: Text(titre, style: _styleTitre(c))),
          ]),
          const SizedBox(height: 18),
          Text.rich(
            v
                ? TextSpan(children: [
                    // The server's name; none = « InformaTech » alone, never an empty bold.
                    TextSpan(text: widget.nom.isEmpty ? 'InformaTech' : '${widget.nom} (InformaTech)', style: gras),
                    const TextSpan(text: _TextesDemande.suiteVerifiee),
                  ])
                : TextSpan(children: [
                    const TextSpan(text: _TextesDemande.nonVerifiee),
                    TextSpan(text: _TextesDemande.dansLeDoute, style: gras),
                  ]),
            style: paragraphe.copyWith(color: c.texte),
          ),
          const SizedBox(height: 12),
          Text(v ? _TextesDemande.doute : _TextesDemande.attendiez, style: paragraphe),
          if (!v) ...[
            const SizedBox(height: 12),
            Container(height: 1, color: c.trait),
            const SizedBox(height: 12),
            // Gon §0: one line, cut with « … »; the id small, under it. Both are what the other side says.
            Text(
              _TextesDemande.nomAnnonce(widget.nom),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(fontSize: 13, height: 21 / 13, color: c.texte2),
            ),
            Text.rich(
              TextSpan(children: [
                const TextSpan(text: _TextesDemande.identifiantAnnonce),
                TextSpan(
                  text: informatechParTrois(widget.identifiant),
                  style: TextStyle(fontFamily: 'Consolas', fontFamilyFallback: const ['Courier New'], color: c.texte),
                ),
              ]),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(fontSize: 13, height: 21 / 13, color: c.texte2),
            ),
          ],
          const SizedBox(height: 20),
          Row(children: [
            Expanded(
              child: FocusTraversalOrder(
                order: const NumericFocusOrder(1),
                child: _Bouton(texte: _TextesDemande.refuser, c: c, focusNode: _refuser, surAppui: _surRefuser),
              ),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: FocusTraversalOrder(
                order: const NumericFocusOrder(2),
                child: _Bouton(texte: _TextesDemande.accepter, c: c, surAppui: _surAccepter),
              ),
            ),
          ]),
        ],
      ),
    );
  }

  /// Board 4: padding 22 26, the tile shield-check beside the title and its line, no button.
  Widget _corpsRefus(_Couleurs c) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(26, 22, 26, 22),
      child: Row(children: [
        _tuile('shield-check', c.succesFond, c.succes),
        const SizedBox(width: 14),
        Expanded(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(_TextesDemande.refusee, style: _styleTitre(c)),
              const SizedBox(height: 3),
              Text(
                widget.verifiee ? _TextesDemande.refuseeVerifiee : _TextesDemande.refuseeNonVerifiee,
                style: TextStyle(fontSize: 14, height: 21 / 14, color: c.texte2),
              ),
            ],
          ),
        ),
      ]),
    );
  }
}
