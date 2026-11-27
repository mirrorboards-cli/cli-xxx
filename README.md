# cli-xxx

`xxx`: nowe `x`, które zastąpi stary `x` i `xx` ([`cli-spec/xxx.typ`](../cli-spec/xxx.typ),
decyzje NX-1…NX-21 i rozdział „Mapa poleceń”). W dniu przełączenia binarka dostaje nazwę `x`.
Do tego dnia `xx` działa obok bez zmian, na tych samych skarbcach i sesjach.

Polecenie ma postać `xxx <zasób> <czasownik> [OBIEKT]`. Każde polecenie korzysta z jednej
wspólnej warstwy w tym crate:

| Moduł | Co robi |
| --- | --- |
| `outcome` | wynik polecenia jako wartość: kod wyjścia 0, 1, 3 (2 daje clap) i kod błędu |
| `output` | `-o`: tekst domyślnie, `-o json` to jeden obiekt na stdout |
| `identity` | `--identity <IDENTITY>` i `--vault <VAULT>` z katalogów skarbców, bez hasła |
| `network` | `--network <NAME>`: wbudowane `mirrorboards` i `~/.config/mirrorboards/networks.toml` |
| `terminal` | pytania, potwierdzenia z `--yes` i sprawdzenie terminala |
| `secrets` | pary `--<sekret>-stdin` i `--<sekret>-file` |
| `session` | sesja skarbca otwarta przez dowolny program (`Client::connect_shared` z xkeys-session) |

Polecenia leżą w `src/commands/`, po module na zasób. Logikę dziedzinową `xxx` bierze tylko
z bibliotek (`xkeys-session`, `xkeys-chain`), nigdy z modułów `src/xx/` ani `src/commands/`
innych narzędzi.

## Budowa i testy

Binarka `xxx` nie może trafić do wspólnego `target/debug` korzenia, więc buduj z własnym
katalogiem:

```sh
CARGO_TARGET_DIR=/tmp/xxx-target cargo test
CARGO_TARGET_DIR=/tmp/xxx-target cargo run -- version
```

Testy są trzech rodzajów:

- `tests/rules.rs` przechodzi całe drzewo poleceń i sprawdza zasady spec: nazwy flag z listy
  (`SHARED_FLAGS`) albo nazwane wyjątki z mapy, kebab-case, formaty `-o`, przykłady każdego
  polecenia, pomoc bez numerów decyzji. Nowa flaga spoza listy wymaga decyzji właściciela
  i wiersza w mapie.
- `tests/binary.rs` uruchamia prawdziwą binarkę z własnym `HOME`: kody wyjścia, rozdział stdout
  i stderr, `-o json`, błąd w JSON, zachowanie bez terminala.
- testy jednostkowe w modułach.
