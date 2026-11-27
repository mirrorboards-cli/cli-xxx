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
z bibliotek (`xkeys-session`, `xkeys-chain`, `xkeys-xxx-cli` z przebiegami skarbców), nigdy
z modułów `src/xx/` ani `src/commands/` innych narzędzi.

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

## Instalacja

Najnowsze wydanie z GitHuba (macOS na Apple Silicon od 15, Linux x64 z glibc od 2.36 i libfido2,
w Debianie i Ubuntu `apt install libfido2-1`):

```sh
curl -fsSL https://raw.githubusercontent.com/mirrorboards-cli/cli-xxx/main/install.sh | sh
xxx update                  # później: najnowsze wydanie w miejsce tego programu
```

`install.sh` sprawdza sha256 i podpis archiwum i kładzie `xxx` w `/usr/local/bin`, a gdy nie
można tam pisać, w `~/.local/bin` (inny katalog: `XXX_INSTALL_DIR`). Nie rusza `xx` ani linku
`git-remote-xgit`. Wydanie to tag `v<wersja>` z archiwami `xxx-macos-arm64.tar.gz`
i `xxx-linux-x64.tar.gz`, każde z `.sha256` i `.sig`.

## Wydanie

1. Wpisy z **Unreleased** w `CHANGELOG.md` przechodzą pod nową wersję, a `Cargo.toml`
   i `Cargo.lock` dostają tę wersję. Przypięcia w `.github-ci/mirror.toml` idą na bieżący `main`
   zależności. Wszystko jest wypchnięte na `main`.
2. Układ CI sprawdza się lokalnie: `git archive` każdego przypięcia do czystego katalogu,
   `.github-ci/Cargo.toml` jako korzeń, a potem `cargo check --locked` z czystym `CARGO_TARGET_DIR`.
   Przypięcia to domknięcie, które liczy `mctl graph mirrorboards-core/mirrorboards-cli/cli-xxx`.
   Archiwa budują `scripts/build-release-macos.sh` (libfido2 statycznie, z Homebrew) i
   `scripts/build-release-linux.sh` (w `rust:1.99-bookworm`). Oba kładą w archiwum `xxx`,
   `pulumi-language-rust` z przypiętego pulumi-rust i `pulumi.toml` z mirrorboard-xxx-cli.
3. Suchy przebieg: `gh workflow run release.yml -R mirrorboards-cli/cli-xxx -f version=vX.Y.Z
   -f draft=false` buduje oba archiwa jako artefakty i nie tworzy wydania.
4. Skarbiec klucza wydań jest otwarty (`xx vault unlock xx-releases`), a potem
   `xxx release publish vX.Y.Z --identity releaser` robi resztę: uruchamia workflow **Release**
   (sekret `MCTL_SSH_KEY` do `mctl sync`), czeka na szkic, pobiera archiwa, sprawdza sha256,
   podpisuje każde archiwum, sprawdza podpisy jak `xxx update`, wgrywa `.sig` i publikuje wydanie.
   Z `--draft` zostawia szkic. Potrzebuje zalogowanego `gh`.

Podpis ma domenę `xxx release v1`, więc podpis wydania `xx` nic nie znaczy dla `xxx`. Klucz jest
ten sam co w `xx` (`xx-releases/releaser`, `RELEASE_KEYS` w `src/release_signature.rs`).
