import 'dart:io';

import 'package:flutter_hbb/common/informatech_identifiant.dart';
import 'package:flutter_test/flutter_test.dart';

// InformaTech C1 (P4, SPEC §1): the request window and the refusal message in the `--cm`. Gon's look and Styx's words
// (Leia/revues/20261220-c1-textes-client.md, « 21/12, after Scylla's conditions ») are read from the sources: the
// window itself runs only in the real `--cm` (Chopper's VM, the 0.8.0 grouped session).
void main() {
  String lire(String p) => File(p).readAsStringSync().replaceAll('\r\n', '\n');
  const nb = '\u00A0';

  test('the declared id is grouped by three from the right, with no-break spaces', () {
    expect(informatechParTrois('987654321'), '987${nb}654${nb}321');
    expect(informatechParTrois('1234567890'), '1${nb}234${nb}567${nb}890');
    expect(informatechParTrois('12'), '12');
    expect(informatechParTrois(''), '');
    // The service sends digits only; anything else is shown untouched, never regrouped.
    expect(informatechParTrois('12 345'), '12 345');
  });

  test("Styx's words, verified and not verified, and the refusal", () {
    final d = lire('lib/desktop/pages/informatech_demande.dart');
    for (final s in [
      "'InformaTech demande à se connecter'",
      "' veut voir votre écran et prendre la main sur cet ordinateur.'",
      "'N’acceptez que si vous attendez cette aide. En cas de doute, refusez et appelez InformaTech au '",
      r"'Demande de connexion\nnon vérifiée'",
      "'Nous n’avons pas pu vérifier que cette demande vient d’InformaTech. '",
      "'Dans le doute, refusez.'",
      r"'Vous attendiez notre aide$_nbsp? Avant d’accepter, appelez $_vousMeme InformaTech au $kInformatechTel.'",
      r"'Nom annoncé$_nbsp: «$_nbsp$nom$_nbsp»'",
      r"'Identifiant annoncé$_nbsp: '",
      "'Connexion refusée'",
      "'InformaTech ne voit pas votre écran.'",
      "'Cette personne ne voit pas votre écran.'",
      r"const String kInformatechTel = '06\u00A080\u00A051\u00A033\u00A042';",
      r"const String _vousMeme = 'vous-\u2060même';",
    ]) {
      expect(d, contains(s), reason: s);
    }
    // Words of the first draft that Scylla's conditions replaced (« our name / another name »).
    for (final s in ['Nom affiché', 'Quelqu’un demande à se connecter', 'Identifiant de la connexion']) {
      expect(d, isNot(contains(s)), reason: s);
    }
  });

  test('Scylla 23/12 (Argos): deaf again on every way back on screen, armed before the window can be seen', () {
    final d = lire('lib/desktop/pages/informatech_demande.dart');
    // Restored, shown (the plugin's `show` only reaches onWindowEvent), and told by showCmWindow before it shows.
    expect(d, contains('  void onWindowRestore() {\n    if (!widget.refus) _rendreSourde();\n  }'));
    expect(d, contains("  void onWindowEvent(String eventName) {\n    if (eventName == 'show' && !widget.refus) _rendreSourde();\n  }"));
    expect(d, contains('  void _surMontree() {\n    if (!widget.refus) _rendreSourde();\n  }'));
    expect(d, contains('final ValueNotifier<int> informatechDemandeMontree = ValueNotifier<int>(0);'));
    expect(d, contains('void informatechDemandeVaSeMontrer() => informatechDemandeMontree.value++;'));
    expect(d, contains('    windowManager.addListener(this);\n    informatechDemandeMontree.addListener(_surMontree);\n    _rendreSourde();'));
    expect(d, contains('    windowManager.removeListener(this);\n    informatechDemandeMontree.removeListener(_surMontree);'));

    // showCmWindow: told before each of its two ways of making the window visible, and nowhere else (the periodic check
    // calls showCmWindow every 500 ms while the window is shown: arming on every call would keep it deaf for ever).
    final m = lire('lib/main.dart');
    final debut = m.indexOf('showCmWindow({bool isStartup = false}) async {');
    final fin = m.indexOf('hideCmWindow({bool isStartup = false}) async {');
    expect(debut, greaterThan(0));
    expect(fin, greaterThan(debut));
    final s = m.substring(debut, fin);
    expect('informatechDemandeVaSeMontrer();'.allMatches(s).length, 2);
    expect('informatechDemandeVaSeMontrer'.allMatches(m).length, 2);
    final premier = s.indexOf('informatechDemandeVaSeMontrer();');
    expect(premier, greaterThan(s.indexOf('if (isStartup) {')));
    expect(premier, lessThan(s.indexOf('windowManager.show(),')));
    final second = s.indexOf('informatechDemandeVaSeMontrer();', premier + 1);
    expect(second, greaterThan(s.indexOf('if (await windowManager.getOpacity() != 1) {')));
    expect(second, lessThan(s.indexOf('await windowManager.setOpacity(1);')));
  });

  test('Gon §1: Refuser has the focus, the first 500 ms answer nothing, Esc and the cross are Refuser', () {
    final d = lire('lib/desktop/pages/informatech_demande.dart');
    expect(d, contains('const Duration kInformatechDemandeSourde = Duration(milliseconds: 500);'));
    expect(d, contains('const Duration kInformatechRefusDuree = Duration(seconds: 10);'));
    expect(d, contains('  void _surRefuser() {\n    if (_sourde || widget.refus) return;\n    widget.surRefuser();\n  }'));
    expect(d, contains('  void _surAccepter() {\n    if (_sourde || widget.refus) return;\n    widget.surAccepter();\n  }'));
    // Deaf again each time the window comes back to the front.
    expect(d, contains('  void onWindowFocus() {\n    if (!widget.refus) _rendreSourde();'));
    expect(d, contains("final _refuser = FocusNode(debugLabel: 'Refuser');"));
    expect(d, contains('_refuser.requestFocus();'));
    expect(d, contains('    } else {\n      _surRefuser();\n    }'));
    // Gon's table: the tiles; verified has no id line.
    expect(d, contains("_tuile('monitor-smartphone', c.surfaceActive, c.accent)"));
    expect(d, contains("_tuile('shield-alert', c.alerteFond, c.alerte)"));
    expect(d, contains("_tuile('shield-check', c.succesFond, c.succes)"));
    expect(d, contains('if (!v) ...['));
    expect(File('assets/lucide-shield-check.svg').existsSync(), isTrue);
  });

  test('the --cm: the request before upstream card, the refusal message keeps the window', () {
    final page = lire('lib/desktop/pages/server_page.dart');
    final cm = page.substring(page.indexOf('class ConnectionManagerState'));
    final demande = cm.indexOf('final demande = serverModel.informatechDemande;');
    expect(demande, greaterThan(0));
    expect(demande, lessThan(cm.indexOf('return serverModel.clients.isEmpty')));
    expect(page, contains('tabController.state.value.tabs.isEmpty && gFFI.serverModel.informatechRefus == null'));
    final modele = lire('lib/models/server_model.dart');
    // The engine's flag, under the name Rust serialises it with.
    expect(modele, contains("informatechVerifiee = json['informatech_verifiee'] as bool?;"));
    expect(lire('../src/ui_cm_interface.rs'), contains('pub informatech_verifiee: Option<bool>,'));
    expect(modele, contains('(c) => c.informatechVerifiee != null && !c.authorized && !c.disconnected'));
    // Every live path that hides the --cm once no client is left waits for the refusal message.
    expect(modele, contains('if (_clients.isEmpty && informatechRefus == null) {\n            hideCmWindow();'));
    expect(modele, contains('if (informatechRefus == null) hideCmWindow();'));
    expect(modele, contains('_clients.isEmpty && informatechRefus == null) {\n        hideCmWindow();'));
    // Upstream never resizes Gon's window into its corner.
    final principal = lire('lib/main.dart');
    expect(
        RegExp(r'if \(!gFFI\.serverModel\.informatechFenetre\) \{\n\s+await windowManager\.setSizeAlignment\(')
            .allMatches(principal)
            .length,
        2);
  });
}
