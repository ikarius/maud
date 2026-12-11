---
titre: Document de test complet
auteur: maud
tags: [test, gfm, code]
---

# Document de test complet

Ce document éprouve Maud sur des cas difficiles. Le front matter ci-dessus ne
doit **pas** s'afficher. Chaque section dit ce qu'on doit voir.

## 1. Titres

# Titre de niveau 1
## Titre de niveau 2
### Titre de niveau 3
#### Titre de niveau 4
##### Titre de niveau 5
###### Titre de niveau 6

Titre Setext de niveau 1
========================

Titre Setext de niveau 2
------------------------

## Un titre avec `du code`, de l'*emphase* et un [lien](https://example.org)

## 2. Texte en ligne

Du *italique*, du _italique aussi_, du **gras**, du __gras aussi__, du
***gras italique***, du ~~barré~~, et du `code en ligne`.

Imbrications : **gras avec *italique dedans* et `code`**, *italique avec
**gras** dedans*, ~~barré avec **gras**~~.

Code avec accents graves : `` `a` `` et ``` `` deux `` ```.

Échappements : \*pas en italique\*, \`pas du code\`, \# pas un titre, \[pas un lien\].

Saut de ligne dur avec deux espaces en fin de ligne :  
cette ligne commence en dessous.

Saut de ligne dur avec une barre oblique inverse :\
cette ligne aussi.

Saut de ligne simple (sans espace) :
cette ligne continue la précédente.

## 3. Liens

- Lien en ligne : [Rust](https://www.rust-lang.org)
- Lien avec titre : [GPUI](https://www.gpui.rs "Le framework de Zed")
- Lien par référence : [la doc de comrak][comrak]
- Référence implicite : [CommonMark][]
- URL nue : https://github.com/zed-industries/zed
- Adresse : <contact@example.org>
- Lien interne (amène son titre en haut de la vue) : [aller aux tableaux](#5-tableaux)
- Lien `mailto:` : [écrire](mailto:personne@example.org)
- Schéma refusé (ne doit rien ouvrir) : [fichier local](file:///etc/passwd)
- Lien très long qui doit revenir à la ligne proprement : [https://example.org/un/chemin/tres/long/qui/ne/finit/pas/vraiment/et/continue/encore](https://example.org/un/chemin/tres/long/qui/ne/finit/pas/vraiment/et/continue/encore)

[comrak]: https://docs.rs/comrak
[CommonMark]: https://commonmark.org

## 4. Listes

### Puces imbriquées

- Premier niveau
  - Deuxième niveau
    - Troisième niveau
      - Quatrième niveau, avec un texte assez long pour revenir à la ligne et
        vérifier que l'indentation de la suite est juste.
  - Retour au deuxième niveau
- Retour au premier niveau

### Numérotées

1. Un
2. Deux
   1. Deux point un
   2. Deux point deux
3. Trois

Une liste qui commence à 7 :

7. Sept
8. Huit
9. Neuf
10. Dix (le numéro s'élargit)

### Tâches

- [x] Lot 1 — titres et paragraphes
- [x] Lot 2 — GFM complet
- [ ] Lot 4 — configuration
  - [x] Sous-tâche faite
  - [ ] Sous-tâche à faire
- [ ] Une tâche avec du `code` et un [lien](https://example.org)

### Items à plusieurs paragraphes

1. Le premier paragraphe de l'item.

   Le second paragraphe du même item, après une ligne vide.

   ```rust
   // Un bloc de code dans un item de liste.
   let x = 42;
   ```

2. L'item suivant, avec une citation :

   > Citée dans une liste.

### Cas limites

- 
- (l'item au-dessus est vide)
- Item suivi d'une sous-liste dont le dernier item est vide :
  - a
  -

Texte juste après les listes : il ne doit pas coller à la liste.

## 5. Tableaux

| Gauche | Centre | Droite | Sans alignement |
|:-------|:------:|-------:|-----------------|
| a | b | c | d |
| texte plus long | `code` | 1 234,56 | **gras** |
| | cellule précédente vide | | |
| un<br>saut | une \| barre échappée | ~~barré~~ | [lien](https://example.org) |

Un tableau dont une cellule est très longue, pour éprouver les hauteurs
inégales (un clic sous « court » doit rester dans « court ») :

| Court | Long |
|---|---|
| court | Une cellule très longue qui revient plusieurs fois à la ligne, parce qu'elle contient beaucoup de mots, de sorte que sa hauteur dépasse nettement celle de la cellule voisine, ce qui éprouve le rattachement des clics. |
| x | y |

Un tableau large :

| Colonne 1 | Colonne 2 | Colonne 3 | Colonne 4 | Colonne 5 | Colonne 6 | Colonne 7 | Colonne 8 |
|---|---|---|---|---|---|---|---|
| valeur | valeur | valeur | valeur | valeur | valeur | valeur | valeur |

## 6. Citations et alertes

> Une citation simple.

> Une citation sur plusieurs paragraphes.
>
> Le second paragraphe.
>
> > Une citation imbriquée.
> >
> > > Et encore une, sur trois niveaux.
>
> - Une liste dans une citation
> - Deuxième item
>
> ```python
> # Du code dans une citation
> print("bonjour")
> ```
>
> ## Un titre dans une citation

> [!NOTE]
> Une note.

> [!TIP]
> Un conseil, avec du **gras** et du `code`.

> [!IMPORTANT]
> Une information importante.

> [!WARNING]
> Un avertissement.

> [!CAUTION]
> Une mise en garde.

> [!NOTE] Titre personnalisé
> Une alerte dont le titre est écrit par l'auteur.

## 7. Code

### Rust

```rust
use std::collections::HashMap;

/// Compte les mots d'un texte.
#[derive(Debug, Default)]
pub struct Compteur<'a> {
    mots: HashMap<&'a str, usize>,
}

impl<'a> Compteur<'a> {
    pub fn ajoute(&mut self, texte: &'a str) {
        for mot in texte.split_whitespace() {
            *self.mots.entry(mot).or_insert(0) += 1;
        }
    }
}

fn main() {
    let mut c = Compteur::default();
    c.ajoute("le chat et le chien");
    println!("{:?} — {} mots", c, c.mots.len());
    let v = vec![1, 2, 3];
    assert_eq!(v.iter().sum::<i32>(), 6);
}
```

### Python

```python
from dataclasses import dataclass

@dataclass
class Point:
    x: float
    y: float

    def norme(self) -> float:
        """Distance à l'origine."""
        return (self.x ** 2 + self.y ** 2) ** 0.5

print(f"{Point(3, 4).norme():.1f}")  # 5.0
```

### Go (tabulations)

```go
package main

import "fmt"

type Forme interface {
	Aire() float64
}

func (c Carre) Aire() float64 {
	return c.cote * c.cote
}

func main() {
	if x := 3; x > 2 {
		fmt.Println("grand", len("abc"))
	}
}
```

### TypeScript et TSX

```typescript
interface Utilisateur {
  id: number;
  nom: string;
  roles?: readonly string[];
}

export async function charge(id: number): Promise<Utilisateur> {
  const r = await fetch(`/api/utilisateurs/${id}`);
  return (await r.json()) as Utilisateur;
}
```

```tsx
export const Carte = ({ titre }: { titre: string }) => (
  <div className="carte">
    <h2>{titre}</h2>
  </div>
);
```

### JavaScript

```js
const doubles = [1, 2, 3].map((n) => n * 2);
console.log(`résultat : ${doubles.join(", ")}`); // 2, 4, 6
```

### Bash et fish

```bash
#!/usr/bin/env bash
set -euo pipefail
for f in *.md; do
    echo "fichier : ${f}" | tr '[:lower:]' '[:upper:]'
done
```

```fish
function salut --argument nom
    if test -n "$nom"
        echo "Bonjour, $nom"
    end
end
```

### Données : JSON, TOML, YAML

```json
{
  "nom": "maud",
  "version": "0.1.0",
  "actif": true,
  "valeurs": [1, 2.5, null]
}
```

```toml
[package]
name = "maud"
edition = "2024"

[dependencies]
gpui = "0.2.2"
```

```yaml
nom: maud
langues:
  - rust
  - python
actif: true
```

### C et C++

```c
#include <stdio.h>

int main(void) {
    for (int i = 0; i < 3; i++) {
        printf("%d\n", i);
    }
    return 0;
}
```

```cpp
#include <vector>

template <typename T>
class Pile {
public:
    void empile(T v) { donnees.push_back(v); }
private:
    std::vector<T> donnees;
};
```

### SQL, HTML, CSS

```sql
SELECT nom, COUNT(*) AS total
FROM commandes
WHERE date > '2026-01-01'
GROUP BY nom
HAVING COUNT(*) > 3
ORDER BY total DESC;
```

```html
<!DOCTYPE html>
<html lang="fr">
  <head>
    <style>
      body { margin: 0; }
    </style>
  </head>
  <body>
    <p class="intro">Bonjour</p>
    <script>
      const x = 1;
    </script>
  </body>
</html>
```

```css
:root {
  --accent: #0b5fcc;
}

.carte:hover > h2 {
  color: var(--accent);
  transition: color 0.2s ease-in-out;
}
```

### Markdown dans du Markdown

````markdown
# Un titre

Du texte avec du `code` et un [lien](https://example.org).

```rust
// un bloc imbriqué
fn foo() {}
```
````

### Diff

```diff
diff --git a/src/main.rs b/src/main.rs
@@ -1,3 +1,3 @@
 fn main() {
-    println!("ancien");
+    println!("nouveau");
 }
```

### Cas limites du code

Une ligne très longue, qui doit défiler horizontalement sans revenir à la ligne :

```rust
let resultat = une_fonction_au_nom_tres_long(premier_argument, deuxieme_argument, troisieme_argument, quatrieme_argument, cinquieme_argument);
```

Une langue inconnue (texte neutre, sans deviner) :

```klingon
Qapla' batlh Daqawlu'taH
```

Sans langue :

```
fn main() { echo "aucune coloration ici" }
```

Chaîne d'info rustdoc (reste neutre pour l'instant) :

```rust,ignore
fn exemple() {}
```

Bloc vide :

```rust
```

Bloc indenté (quatre espaces) :

    texte en bloc indenté
    sur deux lignes

Clôture par tildes :

~~~python
print("tildes")
~~~

Caractères larges et tabulations mêlées :

```text
a	b	c
αβγ	日本語	😀
```

### Mermaid

```mermaid
graph TD
    A[Début] --> B{Choix}
    B -->|oui| C[Fin]
    B -->|non| A
```

## 8. HTML minimal

Raccourcis : <kbd>Ctrl</kbd>+<kbd>C</kbd> pour copier.

Indices et exposants : H<sub>2</sub>O et E=mc<sup>2</sup>.

Un saut<br>de ligne HTML, puis<br/>un autre<BR>en majuscules.

Un commentaire invisible ici : <!-- ce texte ne doit pas s'afficher --> fin.

Une balise inconnue reste littérale : <span style="color:red">rouge ?</span>

<!-- Un bloc de commentaire entier : rien ne s'affiche. -->

<div align="center">
  Un bloc HTML : affiché tel quel, en littéral.
</div>

## 9. Notes de bas de page

Une phrase avec une note[^premiere], une seconde[^deux], et un renvoi de nouveau
à la première[^premiere].

[^premiere]: La première note, citée deux fois.
[^deux]: La seconde, avec du **gras** et du `code`.
[^jamais]: Une note jamais citée : elle ne doit pas s'afficher.

## 10. Images

Images locales réelles, en bloc : un PNG, un JPEG, un SVG, puis un PNG plus
large que la colonne, réduit à sa largeur, proportions gardées :

![Bandeau PNG](img/bandeau.png)

![Photo JPEG](img/photo.jpg)

![Schéma SVG](img/schema.svg)

![Très large](img/tres-large.png)

Image locale absente, en bloc (le texte alternatif s'affiche) :

![Un schéma absent](img/absent.png)

Image distante (jamais chargée : texte alternatif) :

![Logo distant](https://example.org/logo.png)

Image dans une phrase : voici ![une icône](img/icone.png) au milieu du texte.

Badges côte à côte : ![build](https://img.shields.io/badge/build-ok-green) ![licence](https://img.shields.io/badge/licence-MIT-blue)

Image sans texte alternatif :

![](img/sans-alt.png)

## 11. Filets

Trois écritures de filet :

---

***

___

## 12. Typographie et Unicode

Français : « guillemets », l'apostrophe, les espaces insécables avant ; : ! ?

Ligatures (selon la police de code) : `-> => != <= >= === |> ::`

Langues : 日本語のテキスト, 中文文本, 한국어, Ελληνικά, Русский, עברית, العربية.

Émojis : 🦀 🚀 ✅ ⚠️ 👩‍💻 🏳️‍🌈

Un mot très long sans espace : anticonstitutionnellementanticonstitutionnellementanticonstitutionnellement.

Maths : $E = mc^2$, une fraction $\frac{a}{b}$ posée sur la ligne de base,
$\sqrt{x^2 + y^2}$ et $\sum_{i=1}^{n} i = \frac{n(n+1)}{2}$ au fil du texte, puis
en bloc :

$$
\int_0^1 x^2 \, dx = \frac{1}{3}
$$

$$
f(x) = \begin{cases} 1 & x > 0 \\ 0 & \text{sinon} \end{cases}
\qquad
A \xrightarrow{f} B
$$

Une formule invalide garde sa source : $\frac{a}$. Un prix de 5 $ n'est pas une
formule.

## 13. Paragraphe long

Lorem ipsum dolor sit amet, consectetur adipiscing elit. Sed non risus.
Suspendisse lectus tortor, dignissim sit amet, adipiscing nec, ultricies sed,
dolor. Cras elementum ultrices diam. Maecenas ligula massa, varius a, semper
congue, euismod non, mi. Proin porttitor, orci nec nonummy molestie, enim est
eleifend mi, non fermentum diam nisl sit amet erat. Duis semper. Duis arcu
massa, scelerisque vitae, consequat in, pretium a, enim. Pellentesque congue.
Ut in risus volutpat libero pharetra tempor. Cras vestibulum bibendum augue.
Praesent egestas leo in pede. Praesent blandit odio eu enim. Pellentesque sed
dui ut augue blandit sodales.

## 14. À éprouver à la main

- Glisser d'un paragraphe jusque dans un tableau, puis Ctrl+C : les cellules
  sont séparées par des tabulations.
- Triple-clic dans un bloc de code, puis Ctrl+C : la source exacte,
  tabulations comprises.
- Double-clic sur un mot accentué (« éléphant ») : le mot entier.
- Molette horizontale (pavé tactile) sur la longue ligne de code.
- Clic sur un lien externe : il s'ouvre ; glisser depuis un lien : il ne
  s'ouvre pas.
- Ctrl+A puis Ctrl+C : tout le document, structure comprise.
- Survol d'un lien : le curseur devient une main.
- Sous GNOME : glisser depuis le haut de la fenêtre la déplace, un double-clic
  l'agrandit ; les bords et les coins la redimensionnent ; Ctrl+Q ou Ctrl+W la
  ferme.
- Ctrl+T : la table des matières, titres indentés ; un clic sur « 13.
  Paragraphe long » l'amène en haut de la vue ; Ctrl+T la masque.
- Ctrl+F puis « ELEPHANT » : trois occurrences dans cette liste, accents et
  casse ignorés ; Entrée, Maj+Entrée pour parcourir, Échap pour fermer.
