// InformaTech C1 (P4, SPEC §1): the declared id in the not-verified request window. No import: tested on its own
// (test/informatech_demande_test.dart).

/// The declared id, grouped by three from the right with no-break spaces (Gon §1: « 987 654 321 »). Digits only, as
/// the service filters it (src/informatech_acces.rs `identifiant_affiche`); anything else is shown as it is.
String informatechParTrois(String id) {
  if (!RegExp(r'^\d+$').hasMatch(id)) return id;
  final b = StringBuffer();
  for (var i = 0; i < id.length; i++) {
    if (i > 0 && (id.length - i) % 3 == 0) b.write('\u00A0');
    b.write(id[i]);
  }
  return b.toString();
}
