#!/bin/zsh
# Compile l'atelier puis peint un lieu : ./peindre.sh toits dossier [échelle] [regards] [plans] [gauche,droite]
# Un seul tableau à la fois : la carte graphique sert aussi à l'écran.
set -e
ici=${0:A:h}; outil=${TMPDIR:-/tmp}/aero-atelier; mkdir -p $outil
bin=$outil/atelier-$1; lieu=${(C)1}
if [[ ! -x $bin || -n $(find $ici/Moteur.swift $ici/$lieu.swift -newer $bin) ]]; then
  print "let LIEUX: [String: () -> Scene] = [\"$1\": $1]" > $outil/Lieux-$1.swift
  swiftc -O -parse-as-library $ici/Moteur.swift $ici/$lieu.swift $outil/Lieux-$1.swift -o $bin.neuf 2>&1 | grep -v "warning\|note:\|^ *[0-9]* |\|^ *|\|^$\|^ *\`" || true
  mv $bin.neuf $bin
fi
until mkdir $outil/verrou 2>/dev/null; do sleep 1; done
trap 'rmdir $outil/verrou' EXIT INT TERM
$bin "$@"
