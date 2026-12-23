// InformaTech C1 (P4, SPEC §2): the connected window (« Pilule »), what the `--cm` becomes after « Accepter » and for
// a connection let in by a standing agreement, until the connection ends.
//
// Look: Gon's c1-visible SPEC §2, boards 2 and 6 (Jax informatech/brand/05-digital/hub/opmd/c1-visible, frozen 21/12,
// D-243; c1.html `.pilule`, mesures.json `pilule*`), the Hub's own pill (hub/src/components/BandeauDistant.tsx).
// Words: Styx (Leia/revues/20261220-c1-textes-client.md, « Connected » and « 21/12, after Scylla's conditions »).
// Verified or not comes from the engine only (Client.informatechVerifiee), never from the name.
// Nothing here may change without them.

part of 'informatech_arret.dart';

class _TextesPilule {
  static const titreVerifiee = 'InformaTech est connecté';
  static const titreNonVerifiee = 'Quelqu’un est connecté';
  // The Hub's own pill says « à l'instant » under a minute (BandeauDistant.tsx), never « depuis 0 min ».
  static String depuis(int minutes) => minutes < 1 ? 'à l’instant' : 'depuis $minutes min';
  // A standing agreement's connection has no name from the server: the minutes alone.
  static String ligneVerifiee(String nom, int minutes) =>
      nom.isEmpty ? _majuscule(depuis(minutes)) : '$nom · ${depuis(minutes)}';
  // Styx: never the declared name there.
  static String ligneNonVerifiee(int minutes) => 'Connexion non vérifiée · ${depuis(minutes)}';
  static String mini(int minutes) => '$minutes min';
  static const terminer = 'Terminer la session';
  static const reduire = 'Réduire';
  static const pressePapiersVerifiee = 'Le technicien peut copier depuis votre presse-papiers.';
  static const pressePapiersNonVerifiee = 'Cette personne peut copier depuis votre presse-papiers.';

  static String _majuscule(String s) => s.isEmpty ? s : s[0].toUpperCase() + s.substring(1);
}

/// Gon §2: the pill is the same in both themes, always dark.
class _CouleursPilule {
  static const fond = Color.fromRGBO(15, 15, 16, .94);
  static const disque = Color(0xFF141415);
  static const vif = Color(0xFF6FF3D6);
  static const anneauVif = Color(0xFF0F0F10);
  static const titre = Color(0xFFFFFFFF);
  static const ligne = Color(0xFFA1A1A6);
  static const stop = Color(0xFFFF8A80);
  static const stopTexte = Color(0xFF141415);
  static const mini = Color(0xFF8E8E93);
  static const pressePapiers = Color(0xFFFFD28A);
  static const bouclier = Color(0xFFFFD48A);
  static const autre = Color(0xFF8E8E93);
  static const focus = Color(0xFF6FF3D6);
  // `--hub-irise`: 115°, #6FF3D6 0, #4CC9F0 35 %, #8B7CF6 70 %, #E7A6FF 100 %.
  static const irise = [Color(0xFF6FF3D6), Color(0xFF4CC9F0), Color(0xFF8B7CF6), Color(0xFFE7A6FF)];
  static const iriseArrets = [0.0, .35, .70, 1.0];
}

/// Gon §2: the pill edge 18 px from the top of the main screen (as the Hub).
const double kInformatechPiluleHaut = 18;

/// How often the minutes and the permanent date are read again.
const Duration kInformatechPiluleTour = Duration(seconds: 5);

/// The connected window. `verifiee`: true = accepted on the verified window; false = accepted on the NOT verified
/// window (shield, grey line, never our logo, never the name nor the permanent line); null = let in by a standing
/// agreement (ours, no name: the engine only has the declared one there).
class InformatechPilule extends StatefulWidget {
  final bool? verifiee;

  /// Verified only: the server's name.
  final String nom;
  final DateTime depuis;
  final bool pressePapiers;
  final VoidCallback surTerminer;

  const InformatechPilule({
    Key? key,
    required this.verifiee,
    required this.nom,
    required this.depuis,
    required this.pressePapiers,
    required this.surTerminer,
  }) : super(key: key);

  @override
  State<InformatechPilule> createState() => _InformatechPiluleState();
}

class _InformatechPiluleState extends State<InformatechPilule> with WindowListener {
  final _cle = GlobalKey();
  Timer? _tour;
  bool _reduite = false;
  bool _occupe = false;
  String? _permanent;
  Size? _placee;

  bool get _nonVerifiee => widget.verifiee == false;

  @override
  void initState() {
    super.initState();
    windowManager.addListener(this);
    // P4, SPEC §3: the tray finds this window by its title; upstream renames it, never while the pill shows.
    windowManager.setTitle(kInformatechTitreConnecte);
    windowManager.setAlwaysOnTop(true);
    _lirePermanent();
    _tour = Timer.periodic(kInformatechPiluleTour, (_) {
      if (!mounted) return;
      setState(() {});
      _lirePermanent();
    });
    WidgetsBinding.instance.addPostFrameCallback((_) => _placer());
  }

  @override
  void didUpdateWidget(InformatechPilule ancien) {
    super.didUpdateWidget(ancien);
    // Gon §2 and Styx 29/11 (Hub): a reduced pill opens again when the clipboard line appears.
    if (widget.pressePapiers && !ancien.pressePapiers) _reduite = false;
    WidgetsBinding.instance.addPostFrameCallback((_) => _placer());
  }

  @override
  void dispose() {
    windowManager.removeListener(this);
    _tour?.cancel();
    super.dispose();
  }

  /// The tray's « Qui est connecté ? » and its left click bring the window to the front: full size (SPEC §3).
  @override
  void onWindowFocus() {
    if (_reduite) _ouvrir();
  }

  /// Gon §2: can be dragged, never out of the screen.
  @override
  void onWindowMoved() => _garderALEcran();

  /// The date of a standing agreement, as the tray shows it (dd/mm/yyyy); never on the NOT verified pill.
  Future<void> _lirePermanent() async {
    if (_nonVerifiee) return;
    String date = '';
    try {
      date = await bind.mainGetCommon(key: 'informatech-permanent');
    } catch (_) {}
    final lue = RegExp(r'^\d{2}/\d{2}/\d{4}$').hasMatch(date) ? date : null;
    if (mounted && lue != _permanent) {
      setState(() => _permanent = lue);
      WidgetsBinding.instance.addPostFrameCallback((_) => _placer());
    }
  }

  int get _minutes {
    final m = DateTime.now().difference(widget.depuis).inMinutes;
    return m < 0 ? 0 : m;
  }

  void _reduire() {
    if (widget.pressePapiers) return;
    setState(() => _reduite = true);
    WidgetsBinding.instance.addPostFrameCallback((_) => _placer());
  }

  void _ouvrir() {
    setState(() => _reduite = false);
    WidgetsBinding.instance.addPostFrameCallback((_) => _placer());
  }

  void _terminer() {
    if (_occupe) return;
    setState(() => _occupe = true);
    // The window goes by itself when the engine says the connection is gone. Still here after 15 s (the engine's own
    // wait): the button works again, never a dead button on a live connection.
    widget.surTerminer();
    Timer(const Duration(seconds: 15), () {
      if (mounted) setState(() => _occupe = false);
    });
  }

  /// The main screen: the one at the origin (Windows), else the first.
  Future<window_size.Screen?> _ecranPrincipal() async {
    try {
      final ecrans = await window_size.getScreenList();
      if (ecrans.isEmpty) return null;
      return ecrans.firstWhere((e) => e.frame.contains(Offset.zero), orElse: () => ecrans.first);
    } catch (_) {
      return null;
    }
  }

  /// The window is the pill itself, at its exact size; each new size puts it back at the top centre of the main
  /// screen (as the Hub's placer_bandeau). Screen pixels throughout.
  Future<void> _placer() async {
    final boite = _cle.currentContext?.findRenderObject() as RenderBox?;
    if (boite == null || !boite.hasSize) return;
    final taille = boite.size;
    if (taille == _placee) return;
    _placee = taille;
    final ecran = await _ecranPrincipal();
    if (ecran == null) {
      await windowManager.setSize(taille);
      await windowManager.setAlignment(Alignment.topCenter);
      return;
    }
    final e = ecran.scaleFactor;
    final w = (taille.width * e).ceilToDouble();
    final h = (taille.height * e).ceilToDouble();
    final x = ecran.frame.left + ((ecran.frame.width - w) / 2).roundToDouble();
    final y = ecran.frame.top + (kInformatechPiluleHaut * e).roundToDouble();
    await windowManager.setBounds(Rect.fromLTWH(x, y, w, h), ignoreDevicePixelRatio: true);
  }

  /// After a drag: the whole pill back inside the visible part of the screen it is mostly on.
  Future<void> _garderALEcran() async {
    try {
      final ecrans = await window_size.getScreenList();
      if (ecrans.isEmpty) return;
      final r = await windowManager.getBounds(ignoreDevicePixelRatio: true);
      final centre = r.center;
      window_size.Screen ecran = ecrans.first;
      double meilleure = double.infinity;
      for (final s in ecrans) {
        final v = s.visibleFrame;
        if (v.contains(centre)) {
          ecran = s;
          break;
        }
        final dx = centre.dx.clamp(v.left, v.right) - centre.dx;
        final dy = centre.dy.clamp(v.top, v.bottom) - centre.dy;
        final d = dx * dx + dy * dy;
        if (d < meilleure) {
          meilleure = d;
          ecran = s;
        }
      }
      final v = ecran.visibleFrame;
      final x = r.left.clamp(v.left, (v.right - r.width).clamp(v.left, v.right)).toDouble();
      final y = r.top.clamp(v.top, (v.bottom - r.height).clamp(v.top, v.bottom)).toDouble();
      if (x != r.left || y != r.top) {
        await windowManager.setPosition(Offset(x, y), ignoreDevicePixelRatio: true);
      }
    } catch (_) {}
  }

  @override
  Widget build(BuildContext context) {
    final pilule = _reduite ? _mini() : _pleine();
    return DefaultTextStyle.merge(
      style: const TextStyle(fontFamily: 'Poppins', fontFamilyFallback: ['Segoe UI'], color: _CouleursPilule.titre),
      child: Material(
        color: Colors.transparent,
        // The pill keeps its own size whatever the window's size is while it changes.
        child: OverflowBox(
          alignment: Alignment.topLeft,
          minWidth: 0,
          minHeight: 0,
          maxWidth: double.infinity,
          maxHeight: double.infinity,
          child: KeyedSubtree(key: _cle, child: pilule),
        ),
      ),
    );
  }

  /// Gon §2: disc 38 (#141415) with the monogram 22 × 17 and the live dot; NOT verified: shield-alert, no dot.
  Widget _disque() {
    if (_nonVerifiee) {
      return Container(
        width: 38,
        height: 38,
        decoration: const BoxDecoration(color: _CouleursPilule.disque, shape: BoxShape.circle),
        alignment: Alignment.center,
        child: SvgPicture.asset(
          'assets/lucide-shield-alert.svg',
          width: 20,
          height: 20,
          colorFilter: const ColorFilter.mode(_CouleursPilule.bouclier, BlendMode.srcIn),
        ),
      );
    }
    return SizedBox(
      width: 38,
      height: 38,
      child: Stack(children: [
        Container(
          decoration: const BoxDecoration(color: _CouleursPilule.disque, shape: BoxShape.circle),
          alignment: Alignment.center,
          child: SvgPicture.asset('assets/informatech-monogramme.svg', width: 22, height: 17),
        ),
        Positioned(
          right: 0,
          bottom: 1,
          child: Container(
            width: 10,
            height: 10,
            decoration: const BoxDecoration(
              color: _CouleursPilule.vif,
              shape: BoxShape.circle,
              // CSS `0 0 0 2px #0F0F10, 0 0 8px #6FF3D6`: the ring over the glow (Flutter paints the last one on top).
              boxShadow: [
                BoxShadow(color: _CouleursPilule.vif, blurRadius: 8),
                BoxShadow(color: _CouleursPilule.anneauVif, spreadRadius: 2),
              ],
            ),
          ),
        ),
      ]),
    );
  }

  Widget _pleine() {
    final n = _minutes;
    final titre = _nonVerifiee ? _TextesPilule.titreNonVerifiee : _TextesPilule.titreVerifiee;
    final ligne = _nonVerifiee ? _TextesPilule.ligneNonVerifiee(n) : _TextesPilule.ligneVerifiee(widget.nom, n);
    // Gon §2: clipboard first, then the permanent date; never the permanent line when not verified.
    final lignes = <(String, TextStyle, bool)>[
      if (widget.pressePapiers)
        (
          _nonVerifiee ? _TextesPilule.pressePapiersNonVerifiee : _TextesPilule.pressePapiersVerifiee,
          const TextStyle(color: _CouleursPilule.pressePapiers, fontWeight: FontWeight.w600),
          true,
        ),
      if (!_nonVerifiee && _permanent != null)
        (_Textes.permanent(_permanent!), const TextStyle(color: _CouleursPilule.ligne), false),
    ];
    final notes = [for (var i = 0; i < lignes.length; i++) _note(i, lignes[i].$1, lignes[i].$2, annonce: lignes[i].$3)];
    final haute = notes.isNotEmpty;
    final rangee = SizedBox(
      height: 52,
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        _disque(),
        const SizedBox(width: 12),
        Semantics(
          container: true,
          label: '$titre. $ligne',
          excludeSemantics: true,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(titre,
                  maxLines: 1,
                  style: const TextStyle(fontSize: 13.5, height: 1.25, fontWeight: FontWeight.w600)),
              ConstrainedBox(
                // Gon §2: the line is cut with « … » at 190 px; the NOT verified line is never cut.
                constraints: BoxConstraints(maxWidth: _nonVerifiee ? double.infinity : 190),
                child: Text(
                  ligne,
                  maxLines: 1,
                  softWrap: false,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    fontSize: 12,
                    height: 1.25,
                    color: _CouleursPilule.ligne,
                    fontFeatures: [FontFeature.tabularFigures()],
                  ),
                ),
              ),
            ],
          ),
        ),
        const SizedBox(width: 12),
        _BoutonStop(occupe: _occupe, surAppui: _terminer),
        const SizedBox(width: 12),
        // Scylla 29/11 (Hub): the pill cannot be reduced while it shows the clipboard line.
        _BoutonReduire(surAppui: widget.pressePapiers ? null : _reduire),
      ]),
    );
    return _Contour(
      rayon: haute ? 26 : 999,
      autre: _nonVerifiee,
      child: _Glisser(
        child: Padding(
          // CSS padding-bottom 10 and each note's margin-top -2: the notes are moved up, not shrunk (see _note).
          padding: EdgeInsets.fromLTRB(7, 0, 6, haute ? 10 - 2.0 * notes.length : 0),
          child: IntrinsicWidth(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [rangee, ...notes],
            ),
          ),
        ),
      ),
    );
  }

  /// Gon §2: 12/1.4, 50 from the left (under the title), 12 from the right, margin-top -2 each (the `i`-th note sits
  /// 2 × (i + 1) up); wraps inside the pill's width. One note: 76.8 high, as mesures.json `pilule_note`.
  Widget _note(int i, String texte, TextStyle style, {bool annonce = false}) {
    return _SansLargeurPropre(
      child: Transform.translate(
        offset: Offset(0, -2.0 * (i + 1)),
        child: Padding(
          padding: const EdgeInsets.fromLTRB(50, 0, 12, 0),
          child: Semantics(
            liveRegion: annonce,
            child: Text(texte, style: style.copyWith(fontSize: 12, height: 1.4)),
          ),
        ),
      ),
    );
  }

  /// Gon §2: reduced, 44 high, the disc and the minutes only; a click brings it back.
  Widget _mini() {
    return _Contour(
      rayon: 999,
      autre: _nonVerifiee,
      child: Semantics(
        button: true,
        label: _nonVerifiee ? _TextesPilule.titreNonVerifiee : _TextesPilule.titreVerifiee,
        child: FocusableActionDetector(
          mouseCursor: SystemMouseCursors.click,
          shortcuts: const {
            SingleActivator(LogicalKeyboardKey.enter): ActivateIntent(),
            SingleActivator(LogicalKeyboardKey.space): ActivateIntent(),
          },
          actions: {
            ActivateIntent: CallbackAction<ActivateIntent>(onInvoke: (_) {
              _ouvrir();
              return null;
            }),
          },
          child: GestureDetector(
            onTap: _ouvrir,
            child: _Glisser(
              child: Container(
                height: 44,
                padding: const EdgeInsets.fromLTRB(3, 0, 14, 0),
                child: Row(mainAxisSize: MainAxisSize.min, children: [
                  _disque(),
                  const SizedBox(width: 8),
                  Text(
                    _TextesPilule.mini(_minutes),
                    style: const TextStyle(
                      fontSize: 12.5,
                      fontWeight: FontWeight.w600,
                      fontFeatures: [FontFeature.tabularFigures()],
                    ),
                  ),
                ]),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Gon §2: the pill can be dragged. Not window_manager's DragToMoveArea: its double click maximizes the window.
class _Glisser extends StatelessWidget {
  final Widget child;
  const _Glisser({required this.child});

  @override
  Widget build(BuildContext context) {
    return GestureDetector(
      behavior: HitTestBehavior.translucent,
      onPanStart: (_) => windowManager.startDragging(),
      child: child,
    );
  }
}

/// The ground rgb(15 15 16 / .94) and the 1.5 line inside the edge: iridescent (115°), plain #8E8E93 when not
/// verified (Gon §2, c1.html `.pilule::before`, `.pilule--autre::before`).
class _Contour extends StatelessWidget {
  final double rayon;
  final bool autre;
  final Widget child;
  const _Contour({required this.rayon, required this.autre, required this.child});

  @override
  Widget build(BuildContext context) {
    return CustomPaint(
      foregroundPainter: _TraitPilule(rayon: rayon, autre: autre),
      child: ClipRRect(
        borderRadius: BorderRadius.circular(rayon),
        child: ColoredBox(color: _CouleursPilule.fond, child: child),
      ),
    );
  }
}

class _TraitPilule extends CustomPainter {
  final double rayon;
  final bool autre;
  const _TraitPilule({required this.rayon, required this.autre});

  @override
  void paint(Canvas canvas, Size size) {
    const epaisseur = 1.5;
    final boite = Offset.zero & size;
    final r = RRect.fromRectAndRadius(boite.deflate(epaisseur / 2), Radius.circular(rayon));
    final p = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = epaisseur
      ..isAntiAlias = true;
    if (autre) {
      p.color = _CouleursPilule.autre;
    } else {
      // CSS linear-gradient(115deg): the line through the centre, long enough to reach the corners.
      final a = 115 * math.pi / 180;
      final dir = Offset(math.sin(a), -math.cos(a));
      final longueur = (size.width * math.sin(a)).abs() + (size.height * math.cos(a)).abs();
      final c = boite.center;
      p.shader = ui.Gradient.linear(
        c - dir * (longueur / 2),
        c + dir * (longueur / 2),
        _CouleursPilule.irise,
        _CouleursPilule.iriseArrets,
      );
    }
    canvas.drawRRect(r, p);
  }

  @override
  bool shouldRepaint(_TraitPilule ancien) => ancien.rayon != rayon || ancien.autre != autre;
}

/// The notes wrap inside the width of the pill's row and never widen it (CSS: the pill's width comes from its text).
class _SansLargeurPropre extends SingleChildRenderObjectWidget {
  const _SansLargeurPropre({required Widget child}) : super(child: child);

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderSansLargeurPropre();
}

class _RenderSansLargeurPropre extends RenderProxyBox {
  @override
  double computeMinIntrinsicWidth(double height) => 0;

  @override
  double computeMaxIntrinsicWidth(double height) => 0;
}

/// Gon §2: « Terminer la session », 40 high, padding 0 16, #FF8A80, text #141415 13/600, monitor-x 16, 7 between;
/// lighter under the pointer; .7 while the connection ends.
class _BoutonStop extends StatefulWidget {
  final bool occupe;
  final VoidCallback surAppui;
  const _BoutonStop({required this.occupe, required this.surAppui});

  @override
  State<_BoutonStop> createState() => _BoutonStopState();
}

class _BoutonStopState extends State<_BoutonStop> {
  bool _focus = false;
  bool _survol = false;

  @override
  Widget build(BuildContext context) {
    final actif = !widget.occupe;
    Color fond = _CouleursPilule.stop;
    if (_survol && actif) fond = Color.lerp(fond, Colors.white, .06)!;
    return _AnneauFocus(
      focus: _focus,
      rayon: 999,
      child: Semantics(
        button: true,
        enabled: actif,
        label: _TextesPilule.terminer,
        excludeSemantics: true,
        child: FocusableActionDetector(
          enabled: actif,
          onShowFocusHighlight: (v) => setState(() => _focus = v),
          onShowHoverHighlight: (v) => setState(() => _survol = v),
          mouseCursor: actif ? SystemMouseCursors.click : SystemMouseCursors.basic,
          shortcuts: const {
            SingleActivator(LogicalKeyboardKey.enter): ActivateIntent(),
            SingleActivator(LogicalKeyboardKey.space): ActivateIntent(),
          },
          actions: {
            ActivateIntent: CallbackAction<ActivateIntent>(onInvoke: (_) {
              if (actif) widget.surAppui();
              return null;
            }),
          },
          child: GestureDetector(
            onTap: actif ? widget.surAppui : null,
            child: Opacity(
              opacity: actif ? 1 : .7,
              child: Container(
                height: 40,
                padding: const EdgeInsets.symmetric(horizontal: 16),
                decoration: BoxDecoration(color: fond, borderRadius: BorderRadius.circular(999)),
                child: Row(mainAxisSize: MainAxisSize.min, children: [
                  SvgPicture.asset(
                    'assets/lucide-monitor-x.svg',
                    width: 16,
                    height: 16,
                    colorFilter: const ColorFilter.mode(_CouleursPilule.stopTexte, BlendMode.srcIn),
                  ),
                  const SizedBox(width: 7),
                  const Text(
                    _TextesPilule.terminer,
                    maxLines: 1,
                    style: TextStyle(fontSize: 13, fontWeight: FontWeight.w600, color: _CouleursPilule.stopTexte),
                  ),
                ]),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Gon §2: « – », 32 × 32, #8E8E93; under the pointer white on rgb(255 255 255 / .08).
class _BoutonReduire extends StatefulWidget {
  final VoidCallback? surAppui;
  const _BoutonReduire({required this.surAppui});

  @override
  State<_BoutonReduire> createState() => _BoutonReduireState();
}

class _BoutonReduireState extends State<_BoutonReduire> {
  bool _focus = false;
  bool _survol = false;

  @override
  Widget build(BuildContext context) {
    final actif = widget.surAppui != null;
    final allume = _survol && actif;
    return _AnneauFocus(
      focus: _focus,
      rayon: 999,
      child: Semantics(
        button: true,
        enabled: actif,
        label: _TextesPilule.reduire,
        excludeSemantics: true,
        child: FocusableActionDetector(
          enabled: actif,
          onShowFocusHighlight: (v) => setState(() => _focus = v),
          onShowHoverHighlight: (v) => setState(() => _survol = v),
          mouseCursor: actif ? SystemMouseCursors.click : SystemMouseCursors.basic,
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
              width: 32,
              height: 32,
              decoration: BoxDecoration(
                color: allume ? const Color.fromRGBO(255, 255, 255, .08) : Colors.transparent,
                shape: BoxShape.circle,
              ),
              alignment: Alignment.center,
              child: SvgPicture.asset(
                'assets/lucide-minus.svg',
                width: 16,
                height: 16,
                colorFilter: ColorFilter.mode(allume ? Colors.white : _CouleursPilule.mini, BlendMode.srcIn),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Gon §2: focus 2 px #6FF3D6, 2 px away, drawn outside the control so the pill keeps its measures.
class _AnneauFocus extends StatelessWidget {
  final bool focus;
  final double rayon;
  final Widget child;
  const _AnneauFocus({required this.focus, required this.rayon, required this.child});

  @override
  Widget build(BuildContext context) {
    return CustomPaint(
      foregroundPainter: focus ? _PeintureAnneau(rayon) : null,
      child: child,
    );
  }
}

class _PeintureAnneau extends CustomPainter {
  final double rayon;
  const _PeintureAnneau(this.rayon);

  @override
  void paint(Canvas canvas, Size size) {
    final r = RRect.fromRectAndRadius((Offset.zero & size).inflate(3), Radius.circular(rayon));
    canvas.drawRRect(
      r,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2
        ..color = _CouleursPilule.focus,
    );
  }

  @override
  bool shouldRepaint(_PeintureAnneau ancien) => ancien.rayon != rayon;
}
