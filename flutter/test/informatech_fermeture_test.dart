import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_hbb/desktop/opmd_fenetres.dart';
import 'package:flutter_test/flutter_test.dart';

// Adrien 11/12: the viewer window « InformaTech · Bureau à distance » did not close (red X, taskbar « Fermer la
// fenêtre »); the process had to be killed. The OPMD home (D-136) replaced the stock home page, and with it the
// main-window plumbing that page installs in initState: upstream's quit-once-nothing-is-active listener, and the
// handler that hears a session window being shown or hidden.
void main() {
  Future<Set<int>> rejouer(List<MethodCall> appels) async {
    final actives = <int>{0};
    for (final c in appels) {
      await opmdEvenementFenetre(c,
          evenementMontrer: 'show', evenementMasquer: 'hide', montrer: (id) async => actives.add(id), masquer: (id) async => actives.remove(id));
    }
    return actives..remove(0); // the main window's own close unregisters it (tabbar_widget onWindowClose)
  }

  test('a session window shown then hidden leaves nothing active: the quit condition', () async {
    expect(await rejouer(const [MethodCall('show', {'id': 2})]), {2}, reason: 'main closed during a session: the session keeps the viewer');
    expect(await rejouer(const [MethodCall('show', {'id': 2}), MethodCall('hide', {'id': 2})]), isEmpty);
  });

  test('any other call stays unanswered, as before', () {
    Future<void> appel(MethodCall c) =>
        opmdEvenementFenetre(c, evenementMontrer: 'show', evenementMasquer: 'hide', montrer: (_) async {}, masquer: (_) async {});
    expect(appel(const MethodCall('get_screen_list')), throwsA(isA<MissingPluginException>()));
    expect(appel(const MethodCall('show', {'id': 'x'})), throwsA(isA<MissingPluginException>()));
  });

  // Where it is wired: the OPMD home installs both in initState, with the real event names and the real active set,
  // and upstream's listener closes the viewer once that set is empty.
  test('the OPMD home installs the quit listener and the show / hide handler', () {
    final source = File('lib/desktop/pages/opmd_home_page.dart').readAsStringSync().replaceAll('\r\n', '\n');
    final page = source.substring(source.indexOf('class _OpmdHomePageState'));
    final init = RegExp(r'void initState\(\) \{([\s\S]*?)\n  \}').firstMatch(page)!.group(1)!;
    expect(init, contains('rustDeskWinManager.registerActiveWindowListener(onActiveWindowChanged);'));
    expect(init, contains('rustDeskWinManager.setMethodHandler('));
    for (final s in ['opmdEvenementFenetre(', 'evenementMontrer: kWindowEventShow', 'evenementMasquer: kWindowEventHide',
        'montrer: rustDeskWinManager.registerActiveWindow', 'masquer: rustDeskWinManager.unregisterActiveWindow']) {
      expect(init, contains(s));
    }
    final common = File('lib/common.dart').readAsStringSync().replaceAll('\r\n', '\n');
    final quitte = RegExp(r'Future<void> onActiveWindowChanged\(\) async \{([\s\S]*?)\n\}').firstMatch(common)!.group(1)!;
    expect(quitte, contains('getActiveWindows().isEmpty'));
    expect(quitte, contains('await windowManager.close();'));
  });
}
