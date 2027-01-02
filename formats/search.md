# How searches are written

The same text works in the search bar, in saved searches (`.seek`), in filters, in triggers and on the command line. Nothing in it can be wrong: what isn't understood is searched as text, with a hint.

| Written as | Finds |
| --- | --- |
| `blue sky` | names with both words in them |
| `"blue sky"` | names with exactly this in them |
| `blue \| sky`, `blue OR sky` | one or the other. With spaces around it, `\|` divides the whole search; without them, only the two words beside it: `a\|b c` |
| `!sky` | names without it |
| `<blue \| grey> sky` | `< >` keep things together |
| `*.png`, `img?.png`, `a**b` | `*` is any text within a name, `?` one letter, `**` also goes across folders |
| `@song`, `@file`, `@folder`, `@disk` | items of this kind. `@disk` is files and folders. `file:` and `folder:` work too |
| `@audio`, `@image`, `@video`, `@document`, `@note`, `@code`, `@compressed`, `@executable`, `@font` | files by their extension: all sound files, all pictures, and so on |
| `@meal`, `@event when:today`, `@activity when:last-week` | things that apps know, such as meals, events, or what was in front. The app says which kinds of things it has, and brings them when somebody looks for them. Of some there is no end: without `when:` they are looked for in a usual time, such as today, or each of them is found once, as an event that comes each week is one event |
| `#travel`, `#!live` | items with this tag, or without it. `#travel` also finds `#travel/2026` |
| `rating:>4`, `rating:>=4`, `rating:3..4`, `rating:=5` | infos compared with a value: above 4, 4 or more, from 3 to 4, exactly 5 |
| `artist:nina`, `artist:"Nina Simone"`, `artist:=Nina` | infos with this text in them, or exactly this |
| `city:rome;florence` | one of several |
| `rating:*`, `rating:""` | items that have this info, or don't |
| `size:>50mb`, `size:1kb..2kb` | `size:1mb` finds everything that shows as 1 MB |
| `dm:today`, `dm:last-week`, `dm:last7days`, `dm:<2h`, `dm:>1y`, `dm:2026-07` | when it was changed (`dm`) or made (`dc`). `<2h` is less than two hours ago |
| `when:today`, `when:2026-07`, `when:14:00..14:59`, `when:this-week` | things that take place then, whatever the info is called that says so. They are found as well if they only begin or end in this time |
| `ext:png;jpg`, `file-kind:image;video`, `path:umodo`, `in:C:/Work`, `depth:3`, `children:0`, `name-length:>200` | files by their extension, by the kind of file that it stands for, by anything in their path, by the folder they are below, how deep they are, how much is in them, how long their name is |
| `is:hidden`, `!is:system` | what the disk says about them |
| `parent(@album year:1965)` | items whose parent is found by the search in brackets. Also `child`, `sibling`, `relative`, `ancestor`, `descendant`, or `p c s r` |
| `p.album.year:1965`, `p.album:blues` | an info of the parent that is an album, or that album's title. `p` is a parent, `c` a child, `s` a sibling, `r` anything connected; the names can go on: `p.album.p.artist.country:US` |
| `=size / length > 5000` | a formula over the infos that comes out true. It ends at the first space that has no sign beside it: `=rating > 4 blue` also looks for blue |
| `@note titles:"Work; Taxes"` | notes with a title in the text (a heading, as Markdown calls it) that has this in it: "Taxes" below "Work". `links-to:planning` finds those that link to a note, a picture or another file with this name. What stands in files can be searched like all other infos, in [those that Umodex looks into](README.md#items) |
| `content:invoice` | files with this text in them. Slow, so the rest of the search goes first |
| `case:Blue`, `word:sky`, `start:img`, `end:old`, `whole:readme`, `regex:^\d+$` | how a text is compared |
| `count:200` | at most 200 |
| `dupe:name`, `unique:name`, `distinct:artist` | only those that share their name with another one; only those that don't; one for each artist |

Capital letters and accents don't count unless they are asked for with `case:` or `accents:`.

The name of an info has at least two letters in a search: `c:` is a disk, and `p`, `c`, `s` and `r` stand for relations.

A text with a `/` in it (or a `\`, which is the same) is looked for in the whole path, from any folder on: `work/*.png` finds `C:/Old/Work/a.png`, and so does `/work/*.png`. One that begins with a disk begins there: `C:/Work/*.png`. Below a certain folder: `in:/home/me/Work *.png`.

In a path, `**/` stands for any number of folders, also for none: `a/**/b` finds `a/b`, `a/x/b` and `a/x/y/b`.

## Infos as results

`@` and the name of an info finds the values that this info has, each of them once, with how many things have it. That works for every info that isn't the name of a kind of item as well, for tags, and for what every file has.

| Written as | Finds |
| --- | --- |
| `@rating`, `@city`, `@ext`, `@tag`, `@kind` | every rating, city, extension, tag or kind of item that there is |
| `@rating aggregate(1)`, `@added aggregate(month)`, `@size aggregate(100mb)` | the same in steps: a number, a size, `day`, `week`, `month`, `quarter`, `year`, `15 minutes`, `letter`. Without it, more than 100 different numbers or times are put in fitting steps; `aggregate(off)` prevents that |
| `@rating range(>3)` | only values in this range |
| `@city ro` | a plain word is looked for in the value |
| `@rating #live`, `@ext in:C:/Work size:>1mb`, `@rating parent(progress:*)` | the values of those that fit the rest of the search. An info is the child of what it belongs to |
| `@info`, `@info of:song depth:<=3` | the infos themselves: which ones songs have, and how far away the others are: `p.album.p.artist.genre` has the depth 3 |
