function run() {
    var app = Application("Things3");

    var projItems = app.projects();
    var projects = projItems.map(function(p) { return serializeProject(p); });

    var projIds = {};
    for (var i = 0; i < projects.length; i++) {
        projIds[projects[i].id] = true;
    }

    var todos = [];
    var seenIds = {};

    for (var i = 0; i < projItems.length; i++) {
        var projTodos = projItems[i].toDos.whose({status: {_equals: "open"}})();
        for (var j = 0; j < projTodos.length; j++) {
            var t = projTodos[j];
            var id = t.id();
            if (!seenIds[id]) {
                seenIds[id] = true;
                todos.push(serializeToDo(t));
            }
        }
    }

    var listNames = ["Inbox", "Today", "Upcoming", "Anytime", "Someday"];
    for (var l = 0; l < listNames.length; l++) {
        var listTodos = app.lists.byName(listNames[l]).toDos.whose({status: {_equals: "open"}})();
        for (var k = 0; k < listTodos.length; k++) {
            var t = listTodos[k];
            var id = t.id();
            if (!seenIds[id] && !projIds[id]) {
                seenIds[id] = true;
                todos.push(serializeToDo(t));
            }
        }
    }

    var areaItems = app.areas();
    for (var a = 0; a < areaItems.length; a++) {
        var areaTodos = areaItems[a].toDos.whose({status: {_equals: "open"}})();
        for (var b = 0; b < areaTodos.length; b++) {
            var t = areaTodos[b];
            var id = t.id();
            if (!seenIds[id] && !projIds[id]) {
                seenIds[id] = true;
                todos.push(serializeToDo(t));
            }
        }
    }

    return JSON.stringify({ projects: projects, todos: todos });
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

function serializeToDo(t) {
    var project = null;
    try { var p = t.project(); if (p && p.id) { project = { id: p.id(), name: p.name() }; } } catch(e) {}
    var area = null;
    try { var a = t.area(); if (a && a.id) { area = { id: a.id(), name: a.name() }; } } catch(e) {}
    var dueDate = null;
    try { var dd = t.dueDate(); if (dd) { dueDate = isoDate(dd); } } catch(e) {}
    var tags = [];
    try { var tn = t.tagNames(); if (tn) { tags = tn.split(",").map(function(s) { return s.trim(); }).filter(function(s) { return s.length > 0; }); } } catch(e) {}
    return {
        id: t.id(),
        title: t.name(),
        notes: t.notes(),
        status: "open",
        activation_date: null,
        due_date: dueDate,
        tags: tags,
        project: project,
        area: area,
        creation_date: isoDate(t.creationDate()),
        modification_date: isoDate(t.modificationDate()),
        completion_date: null,
        trashed: false
    };
}

function isoDate(d) {
    if (!d) return null;
    var year = d.getFullYear();
    var month = String(d.getMonth() + 1).padStart(2, "0");
    var day = String(d.getDate()).padStart(2, "0");
    return year + "-" + month + "-" + day;
}
