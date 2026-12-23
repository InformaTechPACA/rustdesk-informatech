import 'dart:io';

import 'package:flutter_test/flutter_test.dart';

// InformaTech C1 (P4): « Couper l'accès » in the stop window, when the stop could not be written. Styx's words (23/12),
// Gon's look (board 5 reused, 23/12), Yoda's ruling (23/12). The engine's cut is Zoro's Rust
// (`informatech-couper-acces`); this window only reads its word. Read from the source: the window runs only in the
// real engine (Chopper's VM).
void main() {
  String lire(String p) => File(p).readAsStringSync().replaceAll('\r\n', '\n');

  test("Styx's words", () {
    final a = lire('lib/desktop/pages/informatech_arret.dart');
    for (final s in [
      "couper = 'Couper l’accès'",
      "coupure = 'Coupure…'",
      "coupe = 'Accès à distance coupé sur cet ordinateur'",
      "coupeCorps = 'Personne ne peut plus s’y connecter, même après un redémarrage. InformaTech en sera prévenu.'",
      "nonCoupe = 'L’accès n’a pas pu être coupé'",
      "nonCoupeCorps = 'Appelez InformaTech au \$kInformatechTel.'",
      "sansReponse = 'Coupure non confirmée'",
      "'Appelez InformaTech au \$kInformatechTel\$_nbsp: il vérifiera si l’accès est bien coupé.'",
    ]) {
      expect(a, contains(s), reason: s);
    }
    // Scylla condition 8: never « retiré » on the PC's word (only comments may name it).
    final textes = a.substring(a.indexOf('static const couper ='), a.indexOf('static String permanent('));
    expect(textes.split('\n').where((l) => !l.trimLeft().startsWith('//')).join('\n'), isNot(contains('retiré')));
  });

  test("the engine's words: only 'coupe' says « coupé », anything unknown is « not cut »", () {
    final a = lire('lib/desktop/pages/informatech_arret.dart');
    expect(a, contains("mot = await bind.mainGetCommon(key: 'informatech-couper-acces');"));
    final lecture = a.substring(a.indexOf('_Etape _lireCoupure(String mot) {'));
    final corps = lecture.substring(0, lecture.indexOf('\n}\n'));
    expect(corps, contains("case 'coupe':\n      return _Etape.coupe;"));
    expect(corps, contains("case 'sans-reponse':\n      return _Etape.sansReponse;"));
    expect(corps, contains("case 'non-coupe':\n    default:\n      return _Etape.nonCoupe;"));
  });

  test("Yoda's ruling and Gon's look", () {
    final a = lire('lib/desktop/pages/informatech_arret.dart');
    // Both buttons while the access may be open, after a failure and without an answer too; « coupé »: Fermer only.
    expect(a,
        contains('final ouvert = _etape == _Etape.nonEcrit || _etape == _Etape.nonCoupe || _etape == _Etape.sansReponse;'));
    expect(a, contains('if (ouvert || _etape == _Etape.coupe) ...['));
    // While it runs only « Couper l'accès » waits; « Fermer » and Esc stay usable (only the stop's own run blocks).
    expect(a, contains('surAppui: _coupure ? null : _couper,'));
    expect(a, contains('texte: _coupure ? _Textes.coupure : _Textes.couper,'));
    expect(a, contains('child: _Bouton(texte: _Textes.fermer, c: c, focusNode: _garder, surAppui: _fermer, autofocus: true),'));
    expect(a, contains('    if (_etape == _Etape.enCours) return;\n    _fermer();'));
    // « coupé » closes like « arrêté »; the others never close by themselves.
    expect(a, contains('_Etape.arrete || _Etape.coupe => const Duration(seconds: 10),'));
    // The loader: 14, drawn (no asset outside Gon's fichiers/).
    expect(a, contains('width: 14,\n                    height: 14,\n                    child: CircularProgressIndicator('));
    // The shield while the access may be open.
    expect(a, contains("            ouvert\n                ? _tuile('shield-alert', c.alerteFond, c.alerte)"));
  });
}
