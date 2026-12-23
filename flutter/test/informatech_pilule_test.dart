import 'dart:io';

import 'package:flutter_test/flutter_test.dart';

// InformaTech C1 (P4, SPEC §2): the connected window (« Pilule ») in the `--cm`. Gon's look and Styx's words
// (Leia/revues/20261220-c1-textes-client.md, « Connected » and « 21/12, after Scylla's conditions ») are read from the
// sources: the window itself runs only in the real `--cm` (Chopper's VM, the 0.8.0 grouped session).
void main() {
  String lire(String p) => File(p).readAsStringSync().replaceAll('\r\n', '\n');

  test("Styx's words, verified and not verified", () {
    final p = lire('lib/desktop/pages/informatech_pilule.dart');
    for (final s in [
      "titreVerifiee = 'InformaTech est connecté'",
      "titreNonVerifiee = 'Quelqu’un est connecté'",
      "minutes < 1 ? 'à l’instant' : 'depuis \$minutes min'",
      "'\$nom · \${depuis(minutes)}'",
      "'Connexion non vérifiée · \${depuis(minutes)}'",
      "'\$minutes min'",
      "terminer = 'Terminer la session'",
      "reduire = 'Réduire'",
      "pressePapiersVerifiee = 'Le technicien peut copier depuis votre presse-papiers.'",
      "pressePapiersNonVerifiee = 'Cette personne peut copier depuis votre presse-papiers.'",
    ]) {
      expect(p, contains(s), reason: s);
    }
  });

  test('Gon §2: measures and colours', () {
    final p = lire('lib/desktop/pages/informatech_pilule.dart');
    for (final s in [
      'fond = Color.fromRGBO(15, 15, 16, .94)',
      'irise = [Color(0xFF6FF3D6), Color(0xFF4CC9F0), Color(0xFF8B7CF6), Color(0xFFE7A6FF)]',
      'iriseArrets = [0.0, .35, .70, 1.0]',
      'final a = 115 * math.pi / 180;',
      'const epaisseur = 1.5;',
      'const double kInformatechPiluleHaut = 18;',
      "SvgPicture.asset('assets/informatech-monogramme.svg', width: 22, height: 17)",
      'stop = Color(0xFFFF8A80)',
      'stopTexte = Color(0xFF141415)',
      'pressePapiers = Color(0xFFFFD28A)',
      'bouclier = Color(0xFFFFD48A)',
      'autre = Color(0xFF8E8E93)',
      'height: 52,',
      'height: 44,',
      'height: 40,',
      'width: 32,',
      'constraints: BoxConstraints(maxWidth: _nonVerifiee ? double.infinity : 190)',
      'rayon: haute ? 26 : 999',
      'padding: const EdgeInsets.fromLTRB(50, 0, 12, 0)',
    ]) {
      expect(p, contains(s), reason: s);
    }
    for (final a in ['lucide-monitor-x.svg', 'lucide-minus.svg', 'informatech-monogramme.svg']) {
      expect(File('assets/$a').existsSync(), isTrue, reason: a);
    }
  });

  test('not verified: never our logo, the name nor the permanent line; clipboard first', () {
    final p = lire('lib/desktop/pages/informatech_pilule.dart');
    final disque = p.substring(p.indexOf('Widget _disque() {'), p.indexOf('Widget _pleine() {'));
    // The shield branch returns before the monogram.
    expect(disque.indexOf("'assets/lucide-shield-alert.svg'"),
        lessThan(disque.indexOf("'assets/informatech-monogramme.svg'")));
    expect(p, contains('static String ligneNonVerifiee(int minutes) =>'));
    expect(p, contains('if (!_nonVerifiee && _permanent != null)'));
    expect(p, contains('    if (_nonVerifiee) return;\n    String date'));
    final presse = p.indexOf('if (widget.pressePapiers)\n        (\n          _nonVerifiee ? _TextesPilule.pressePapiersNonVerifiee');
    expect(presse, greaterThan(0));
    expect(presse, lessThan(p.indexOf('if (!_nonVerifiee && _permanent != null)')));
    // Scylla 29/11 (Hub): no reducing while the clipboard line shows; it opens again when the line appears.
    expect(p, contains('_BoutonReduire(surAppui: widget.pressePapiers ? null : _reduire)'));
    expect(p, contains('if (widget.pressePapiers && !ancien.pressePapiers) _reduite = false;'));
    // The tray's « Qui est connecté ? » brings it back full size.
    expect(p, contains('  void onWindowFocus() {\n    if (_reduite) _ouvrir();'));
  });

  test('the --cm: the pill after the request, upstream never hides, minimizes or renames it', () {
    final page = lire('lib/desktop/pages/server_page.dart');
    final cm = page.substring(page.indexOf('class ConnectionManagerState'));
    final pilule = cm.indexOf('final connexion = serverModel.informatechConnexion;');
    expect(pilule, greaterThan(cm.indexOf('final demande = serverModel.informatechDemande;')));
    expect(pilule, lessThan(cm.indexOf('return serverModel.clients.isEmpty')));
    // Any connection in on the NOT verified window wins (Styx); the name only from a verified click.
    expect(cm, contains('verifiee: nonVerifiee ? false : connexion.informatechVerifiee,'));
    expect(cm, contains("nom: connexion.informatechVerifiee == true ? connexion.name : '',"));
    expect(page, isNot(contains('windowManager.setTitle(getWindowNameWithId(')));
    expect(page, contains('windowManager.setTitle(kInformatechTitreConnecte);'));
    final modele = lire('lib/models/server_model.dart');
    expect(modele, contains('if (client.authorized && isDesktop && !informatechFenetre) {'));
    expect(modele, contains('informatechRefus != null || informatechDemande != null || informatechConnexion != null;'));
    // « Accepter » no longer puts upstream's card back in its corner.
    final accepter = modele.substring(modele.indexOf('void informatechAccepter('));
    expect(accepter.substring(0, accepter.indexOf('\n  }')), isNot(contains('setSizeAlignment')));
    // Never window_manager's drag area: its double click maximizes the window.
    expect(lire('lib/desktop/pages/informatech_pilule.dart'), isNot(contains('DragToMoveArea(')));
  });
}
