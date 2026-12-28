# nekodrop-bar

[English](README.md) · [简体中文](README.zh-CN.md) · [Русский](README.ru.md) · **Română**

Un buton [nekodrop](https://github.com/zheznanohana/nekodrop) pentru bara de activități [WinRust](https://github.com/HuhDept/WinRust), în spațiul dintre pictogramele de stare și ceas, plus o temă nekodrop în culorile barei dvs.

![Butonul de pe bară: nekodrop pornit, oprit și sub cursor](docs/button.png)

*Butonul este desenat peste captura unei bare reale (stilul „dock”, scalare 125 %).*

- **Treaz sau adormit.** Pisica este luminoasă și cu ochii deschiși cât timp rulează nekodrop, estompată și cu ochii închiși când nu rulează.
- **Un clic** deschide un panou mic: AirDrop pentru 5 minute cu numărătoare inversă, *Deschide nekodrop* și *Trimite fișiere*. **Trageți fișiere** pe pisică pentru a le trimite. **Clic dreapta** pentru meniu.
- **Propriul halou.** Pisica se luminează ca restul barei, iar halourile ceasului și ale pictogramelor se opresc îngrijit înaintea ei.
- **Un singur aspect.** Culorile vin din stilul WinRust activ, inclusiv cele personalizate. *Stil ca al barei…* oferă programului nekodrop o temă din aceeași paletă; nekodrop întreabă înainte să o instaleze.
- **AirDrop pentru 5 minute.** Țineți AirDrop oprit în nekodrop și porniți-l din panou doar când aveți nevoie. Se oprește singur, dar nu în mijlocul unui transfer.
- **Patru limbi.** Engleză, chineză, rusă și română, după limba Windows.
- **Nu deranjează.** Nu preia niciodată focalizarea, alunecă și se ascunde împreună cu bara. Niciun fișier WinRust sau nekodrop nu este modificat și nu sunt necesare drepturi de administrator.

Este un supliment neoficial, fără legătură cu nekodrop sau WinRust și neaprobat de acestea. Nu conține niciunul dintre ele. Descărcați nekodrop doar din [versiunile oficiale](https://github.com/zheznanohana/nekodrop/releases): dacă nu este instalat, butonul deschide acea pagină.

## De ce „AirDrop pentru 5 minute”

În modul nekodrop „AirDrop doar la partajare”, placa Wi-Fi este luată de la Windows ori de câte ori un iPhone din apropiere deschide AirDrop, oricui i-ar aparține. Într-un hotel sau la birou, Wi-Fi-ul dvs. cade atunci la întâmplare. Modul „Wi-Fi și AirDrop împreună” evită asta, dar nu orice placă și rețea îl suportă.

- Butonul din panou apare cât timp AirDrop este oprit în nekodrop și serviciul acestuia rulează. Orice alt mod este alegerea dvs. și nu este modificat.
- **Wi-Fi se poate întrerupe în aceste minute** și revine după oprirea AirDrop, de obicei într-un minut.
- Dacă între timp butonul este închis sau cade, AirDrop este oprit la ieșirea sau la următoarea pornire a butonului. *Pornește cu Windows* asigură acest lucru și după o repornire.
- Cronometrul a fost testat cu un înlocuitor al serviciului nekodrop, dar nu încă într-o sesiune completă de 5 minute pe o placă reală.

Dacă Wi-Fi nu revine, folosiți din nekodrop **meniul Start → nekodrop - restore Windows Wi-Fi**.

## Compilare

Necesită Windows 10 sau 11, Rust 1.90 sau mai nou și instrumentele de compilare MSVC.

```powershell
cargo build --release
.\target\release\nekodrop-bar.exe
```

| Argument | |
|---|---|
| `--autostart` / `--autostart off` | Pornire la conectare (o sarcină a utilizatorului curent în Planificatorul de activități) |
| `--airdrop` / `--airdrop off` | Începe sau încheie cele 5 minute, pentru o combinație de taste. Butonul trebuie să ruleze |
| `--theme file.nekotheme` | Scrie într-un fișier tema pentru stilul WinRust activ |
| `--offset 8` | Mută butonul spre stânga, în pixeli la scalare 100 %; apoi reporniți-l |
| `--quit` | Închide butonul pornit |

[`themes/winrust-dock.nekotheme`](themes/winrust-dock.nekotheme) este tema pentru stilul „dock”, gata de tras în **Settings → General** (Setări → General) din nekodrop.

Pentru a elimina tot, dezactivați în meniu *Pornește cu Windows*, alegeți *Elimină de pe bară* și ștergeți exe-ul.

## Limitări

- WinRust nu permite adăugarea unui buton, așa că aceasta este o fereastră mică așezată chiar deasupra barei. Poziția este calculată cu regula WinRust pentru lățimea ceasului. Cu un format de ceas sau o dimensiune de text personalizată, corectați-o cu `--offset`.
- Nu există buton pe o bară verticală sau pe al doilea monitor. Stilul Oxid și bara cu butoane de alimentare așază altfel această zonă și nu au fost testate.

## Idei

Sugestiile sunt binevenite: [trimiteți una](https://github.com/AgressiveRuiner/nekodrop-bar/issues/new?template=suggestion.yml). Pe listă până acum:

- alegerea duratei pentru care AirDrop rămâne pornit
- o notificare când revine Wi-Fi
- progresul transferului în panou
- un buton pe al doilea monitor și pe o bară verticală

## Mulțumiri

- **[Leveler](https://github.com/AgressiveRuiner/leveler)**, alt proiect al meu: meniul, funcțiile de desenare, citirea paletei WinRust și pornirea automată prin Planificator au fost luate din el și adaptate.
- **[WinRust](https://github.com/HuhDept/WinRust)** (MIT OR Apache-2.0): paletele stilurilor și regula de așezare a ceasului.
- **[nekodrop](https://github.com/zheznanohana/nekodrop)** de zheznanohana și colaboratorii (GPL-2.0): aplicația pe care o deschide acest buton. Nu este folosit nimic din codul sau grafica ei; pisica este desenată de la zero.

Scris cu ajutorul Claude Code.

## Licență

[MIT](LICENSE-MIT) sau [Apache-2.0](LICENSE-APACHE), la alegere.
