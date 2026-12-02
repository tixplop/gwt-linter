#!/bin/sh
# Installe gwt-fork-linter depuis la dernière release GitHub (Linux x86_64).
set -eu

URL=${GWT_FORK_LINTER_URL:-https://github.com/tixplop/gwt-linter}
DEST=${GWT_FORK_LINTER_INSTALL_DIR:-$HOME/.local/bin}

echec() {
    echo "erreur : $*" >&2
    exit 1
}

systeme=$(uname -s)
machine=$(uname -m)
[ "$systeme" = "Linux" ] && [ "$machine" = "x86_64" ] ||
    echec "système non pris en charge ($systeme $machine) : seul Linux x86_64 est disponible"
command -v curl >/dev/null 2>&1 || echec "curl est introuvable : installez-le puis relancez"

if [ -n "${GWT_FORK_LINTER_VERSION:-}" ]; then
    tag=$GWT_FORK_LINTER_VERSION
else
    final=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$URL/releases/latest") ||
        echec "impossible de trouver la dernière release de $URL"
    tag=${final##*/}
    [ -n "$tag" ] || echec "version de la dernière release introuvable"
fi

nom="gwt-fork-linter-$tag-x86_64-linux"
tmp=$(mktemp -d) || echec "impossible de créer un dossier temporaire"
trap 'rm -rf "$tmp"' EXIT HUP INT TERM

for f in "$nom.tar.gz" "$nom.tar.gz.sha256"; do
    curl -fsSL -o "$tmp/$f" "$URL/releases/download/$tag/$f" ||
        echec "téléchargement impossible : $URL/releases/download/$tag/$f"
done

(cd "$tmp" && sha256sum -c "$nom.tar.gz.sha256" >/dev/null 2>&1) ||
    echec "somme de contrôle invalide pour $nom.tar.gz : rien n'est installé"

tar xzf "$tmp/$nom.tar.gz" -C "$tmp" || echec "extraction de l'archive impossible"
mkdir -p "$DEST" || echec "impossible de créer $DEST"
cp "$tmp/$nom/gwt-fork-linter" "$DEST/gwt-fork-linter" || echec "copie du binaire impossible dans $DEST"
chmod 755 "$DEST/gwt-fork-linter"
echo "gwt-fork-linter $tag installé dans $DEST/gwt-fork-linter"

case ":$PATH:" in
    *":$DEST:"*) ;;
    *) echo "attention : $DEST n'est pas dans le PATH ; ajoutez-le, par exemple : export PATH=\"$DEST:\$PATH\"" ;;
esac
