import 'package:flutter/services.dart';

/// Window events the OPMD main window answers. D-136 replaced the stock home page, which answered them in its
/// initState: without them a session window's show / hide never reached the main window, and upstream's
/// onActiveWindowChanged, which quits once no window is active, never ran (Adrien 11/12: the viewer could not be
/// closed). Any other call stays unanswered, as it was.
Future<void> opmdEvenementFenetre(
  MethodCall call, {
  required String evenementMontrer,
  required String evenementMasquer,
  required Future<void> Function(int id) montrer,
  required Future<void> Function(int id) masquer,
}) async {
  final arguments = call.arguments;
  final id = arguments is Map ? arguments['id'] : null;
  if (id is int && call.method == evenementMontrer) return montrer(id);
  if (id is int && call.method == evenementMasquer) return masquer(id);
  throw MissingPluginException();
}
