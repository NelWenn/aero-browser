(function () {
  "use strict";
  var body = document.body;
  var kind = body.getAttribute("data-kind") || "light";
  var index = body.getAttribute("data-index") || "0";
  var list = document.getElementById("rows");
  var count = kind === "heavy" ? 900 : (kind === "medium" ? 220 : 24);
  var frag = document.createDocumentFragment();
  for (var i = 0; i < count; i++) {
    var row = document.createElement("div");
    row.className = "row-item";
    var idx = document.createElement("span");
    idx.className = "idx";
    idx.textContent = String(i + 1);
    var sw = document.createElement("span");
    sw.className = "swatch";
    var txt = document.createElement("span");
    txt.textContent = "Onglet " + index + " (" + kind + ") — entrée de contenu reproductible " + (i + 1) + " — lorem ipsum aero tab bench";
    row.appendChild(idx);
    row.appendChild(sw);
    row.appendChild(txt);
    frag.appendChild(row);
  }
  if (list) list.appendChild(frag);

  // Ballast mémoire contrôlé (retenu volontairement pour différencier les profils).
  window.__aeroBenchBallast = [];
  if (kind === "heavy") {
    for (var b = 0; b < 12; b++) {
      var arr = new Array(90000);
      for (var j = 0; j < arr.length; j++) arr[j] = "heavy-" + index + "-" + b + "-" + j;
      window.__aeroBenchBallast.push(arr);
    }
  } else if (kind === "medium") {
    for (var m = 0; m < 3; m++) {
      var arr2 = new Array(20000);
      for (var k = 0; k < arr2.length; k++) arr2[k] = "medium-" + index + "-" + k;
      window.__aeroBenchBallast.push(arr2);
    }
  }
  console.log("AERO_TAB_LOADED " + JSON.stringify({ index: index, kind: kind, rows: count, t: Math.round(performance.now()) }));
})();
