function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
    var t = app.toDos.byId(args.id);
    var trashed = false;
    try { app.lists.byName("Trash").toDos.byId(args.id); trashed = true; } catch(e) {}
    return JSON.stringify(serializeToDo(t, trashed));
}

function serializeToDo(t, trashed) {
    var project = null;
    try { var p = t.project(); if (p && p.id) { project = { id: p.id(), name: p.name() }; } } catch(e) {}
    var area = null;
    try { var a = t.area(); if (a && a.id) { area = { id: a.id(), name: a.name() }; } } catch(e) {}
    var activationDate = null;
    try { var ad = t.activationDate(); if (ad) { activationDate = isoDate(ad); } } catch(e) {}
    var dueDate = null;
    try { var dd = t.dueDate(); if (dd) { dueDate = isoDate(dd); } } catch(e) {}
    var completionDate = null;
    try { var cd = t.completionDate(); if (cd) { completionDate = isoDate(cd); } } catch(e) {}
    var tags = [];
    try { var tn = t.tagNames(); if (tn) { tags = tn.split(",").map(function(s) { return s.trim(); }).filter(function(s) { return s.length > 0; }); } } catch(e) {}
    return {
        id: t.id(),
        title: t.name(),
        notes: t.notes(),
        status: t.status(),
        activation_date: activationDate,
        due_date: dueDate,
        tags: tags,
        project: project,
        area: area,
        creation_date: isoDate(t.creationDate()),
        modification_date: isoDate(t.modificationDate()),
        completion_date: completionDate,
        trashed: trashed === true
    };
}

function isoDate(d) {
    if (!d) return null;
    var year = d.getFullYear();
    var month = String(d.getMonth() + 1).padStart(2, "0");
    var day = String(d.getDate()).padStart(2, "0");
    return year + "-" + month + "-" + day;
}
