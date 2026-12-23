function run(argv) {
    var app = Application("Things3");
    var projects = app.projects();
    return JSON.stringify(projects.map(function(p) { return serializeProject(p); }));
}

function serializeProject(p) {
    var area = null;
    try { var a = p.area(); if (a && a.id) { area = { id: a.id(), name: a.name() }; } } catch(e) {}
    var activationDate = null;
    try { var ad = p.activationDate(); if (ad) { activationDate = isoDate(ad); } } catch(e) {}
    var dueDate = null;
    try { var dd = p.dueDate(); if (dd) { dueDate = isoDate(dd); } } catch(e) {}
    var completionDate = null;
    try { var cd = p.completionDate(); if (cd) { completionDate = isoDate(cd); } } catch(e) {}
    var tags = [];
    try { var tn = p.tagNames(); if (tn) { tags = tn.split(",").map(function(s) { return s.trim(); }).filter(function(s) { return s.length > 0; }); } } catch(e) {}
    return {
        id: p.id(),
        title: p.name(),
        notes: p.notes(),
        status: p.status(),
        activation_date: activationDate,
        due_date: dueDate,
        tags: tags,
        area: area,
        creation_date: isoDate(p.creationDate()),
        modification_date: isoDate(p.modificationDate()),
        completion_date: completionDate
    };
}

function isoDate(d) {
    if (!d) return null;
    var year = d.getFullYear();
    var month = String(d.getMonth() + 1).padStart(2, "0");
    var day = String(d.getDate()).padStart(2, "0");
    return year + "-" + month + "-" + day;
}
