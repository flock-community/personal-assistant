function run(argv) {
    var app = Application("Things3");
    var areas = app.areas();
    return JSON.stringify(areas.map(function(a) {
        var tags = [];
        try { var tn = a.tagNames(); if (tn) { tags = tn.split(",").map(function(s) { return s.trim(); }).filter(function(s) { return s.length > 0; }); } } catch(e) {}
        return { id: a.id(), name: a.name(), tags: tags };
    }));
}
