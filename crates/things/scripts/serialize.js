function isoDate(d) {
    if (!d) return null;
    var year = d.getFullYear();
    var month = String(d.getMonth() + 1).padStart(2, "0");
    var day = String(d.getDate()).padStart(2, "0");
    return year + "-" + month + "-" + day;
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
    var out = {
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
        completion_date: completionDate
    };
    if (trashed !== undefined) out.trashed = trashed === true;
    return out;
}

function splitTags(names) {
    return (names || "").split(",").map(function(s) { return s.trim(); }).filter(function(s) { return s.length > 0; });
}

// One Apple event per property instead of several per item: a long list is read in under a second, not in a minute.
// The columns only belong together when the list did not change in between, so the ids are compared afterwards.
function readItems(items, inProjects) {
    for (var attempt = 0; attempt < 3; attempt++) {
        var ids = items.id();
        if (ids.length === 0) return [];
        var titles = items.name();
        var notes = items.notes();
        var statuses = items.status();
        var activationDates = items.activationDate();
        var dueDates = items.dueDate();
        var tagNames = items.tagNames();
        var projectIds = inProjects ? items.project.id() : [];
        var projectNames = inProjects ? items.project.name() : [];
        var areaIds = items.area.id();
        var areaNames = items.area.name();
        var creationDates = items.creationDate();
        var modificationDates = items.modificationDate();
        var completionDates = items.completionDate();
        if (items.id().join() !== ids.join()) continue;
        return ids.map(function(id, i) {
            var item = {
                id: id,
                title: titles[i],
                notes: notes[i],
                status: statuses[i],
                activation_date: isoDate(activationDates[i]),
                due_date: isoDate(dueDates[i]),
                tags: splitTags(tagNames[i]),
                area: areaIds[i] ? { id: areaIds[i], name: areaNames[i] } : null,
                creation_date: isoDate(creationDates[i]),
                modification_date: isoDate(modificationDates[i]),
                completion_date: isoDate(completionDates[i])
            };
            if (inProjects) item.project = projectIds[i] ? { id: projectIds[i], name: projectNames[i] } : null;
            return item;
        });
    }
    throw new Error("the list kept changing while it was read");
}

function readToDos(toDos) {
    return readItems(toDos, true);
}

function readProjects(projects) {
    return readItems(projects, false);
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
