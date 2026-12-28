"""Private cross-check. Supply an extracted unshield root and a current SDD index."""
import json
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

root = Path(sys.argv[1])
english = root / 'COMMON_SDD_DATA_RULES_LANG_EN'
gradex = root / 'COMMON_SDD_DATA_RULES_SDD_BASE/data/gradex'
index = json.loads(Path(sys.argv[2]).read_bytes())['guidance']
help_file = root / 'COMMON_SDD_DATA_DTC_HELP_LANG_EN/rds-dtc-help/dtcFaultTypes.xml'
assert index['failures'] == {n.attrib['number']: n.text.strip() for n in ET.parse(help_file).iter('faultType')
                             if n.attrib['number'] != '-1'}
paths = {}


def walk(parent, prefix, names):
    for item in parent.findall('TAXONOMY-ITEM'):
        key = prefix + '/' + item.attrib['id']
        labels = names + [item.findtext('Properties/name').strip()]
        paths[key] = ' › '.join(labels)
        walk(item, key, labels)


walk(ET.parse(english / 'gradex/Common/Symptom_List/SymptomList.xml').find('TAXONOMY-SET'), '', [])
assert len(paths) == 2010
cursor = 0
for stem, group in [('L322_MY04_50', 'MY04_5'), ('L322_MY06_00', 'MY06'),
                    ('L322_MY07_00', 'MY07'), ('L322_MY10_00', 'MY10')]:
    source = ET.parse(gradex / stem / 'spa/recommendations' / (stem + '_SPA.xml'))
    references = ET.parse(english / 'odyssey-deliverable' / (stem + '.xml'))
    ids = {x.attrib['proc-uid'] for x in references.iter('spa-pinpoint-procref')}
    for node in source.iter('FORD-SYMPTOM-MAP-RULE'):
        dtc = node.find('.//VDATA-DTC').attrib
        ref = node.find('.//procref').attrib
        conditions = []
        expressions = []
        symptom_path = None
        for term in node.findall('FORD-SYMPTOM-MAP-TERM'):
            qualifier = term.find('.//VDATA-QUALIFIER')
            if qualifier is not None:
                conditions.append(dict(key=qualifier.attrib['id'], value=term.findtext('.//string2'),
                                       negated=term.get('not') == 'true'))
            href = term.find('Properties/symptom').get('{http://www.w3.org/1999/xlink}href')
            if href:
                if '#SymptomList/' in href:
                    symptom_path = href.split('#SymptomList')[1]
                else:
                    expressions.append(href.split('#')[1])
        assert symptom_path
        expected = dict(group=group, id=node.attrib['id'], module=dtc['moduleId'],
                        code=dtc['id'].upper(), failure=int(dtc['failureCode']) if 'failureCode' in dtc else None,
                        path=symptom_path, symptom=paths.get(symptom_path), procedure=ref['proc-uid-ref'],
                        title=ref['title'], linked=ref['proc-uid-ref'] in ids,
                        conditions=conditions, expressions=expressions)
        assert expected == index['rules'][cursor], (group, cursor)
        cursor += 1
assert cursor == len(index['rules']) == 9594
print(cursor, 'rules match, including conditions, subtype, symptom and English link status')
