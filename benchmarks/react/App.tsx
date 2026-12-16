import React, {useMemo, useRef, useState} from 'react';
import {FlatList, Keyboard, Pressable, StyleSheet, Text, TextInput, View} from 'react-native';
import {SafeAreaProvider, SafeAreaView} from 'react-native-safe-area-context';

const titles = ['Salt and Stars', 'The Long Crossing', 'A Quiet Island', 'Paper Moons',
  'North of June', 'The Last Orchard', 'Wild Harbour', 'Blue Hour'];
const authors = ['Ada Reed', 'Evan Grey', 'Lina Park', 'James Bell',
  'Mina Hart', 'Owen Lee', 'Ria Moss', 'Leo Wells'];
const colors = ['#1B645B', '#934839', '#344B79', '#6E426D'];
const books = Array.from({length: 10000}, (_, i) => ({
  id: i, title: titles[i % 8], author: authors[i % 8], read: i % 4 === 0,
}));
const teal = '#07594F';
const ink = '#112F39';
const muted = '#536872';

function Shelf() {
  const [query, setQuery] = useState('');
  const [filter, setFilter] = useState(0);
  const [finished, setFinished] = useState(2500);
  const list = useRef<FlatList>(null);
  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q && !filter) return books;
    return books.filter(b => (!filter || b.read === (filter === 2)) &&
      (!q || b.title.toLowerCase().includes(q) || b.author.toLowerCase().includes(q)));
  }, [filter, query, finished]);

  return <SafeAreaView style={s.page}>
    <View style={s.header}>
      <Text accessibilityRole="header" style={s.heading}>Reading list</Text>
      <Text style={s.label}>{finished} read</Text>
    </View>
    <TextInput style={s.search} accessibilityLabel="Search books" placeholder="Search books"
      placeholderTextColor={muted} value={query} onChangeText={q => {
        list.current?.scrollToOffset({offset: 0, animated: false});
        setQuery(q);
      }} />
    <View style={s.filters}>
      {['All', 'To read', 'Finished'].map((name, i) => (
        <Pressable key={name} accessibilityRole="button" accessibilityState={{selected: i === filter}}
          style={[s.button, i === filter && {backgroundColor: teal}]} onPress={() => {
            Keyboard.dismiss();
            list.current?.scrollToOffset({offset: 0, animated: false});
            setFilter(i);
          }}>
          <Text style={[s.label, i === filter && {color: 'white'}]}>{name}</Text>
        </Pressable>
      ))}
    </View>
    <FlatList ref={list} data={visible} extraData={finished} style={{flex: 1}}
      ListEmptyComponent={<Text>No matching books</Text>}
      keyExtractor={item => String(item.id)}
      getItemLayout={(_, i) => ({length: 80, offset: 80 * i, index: i})}
      renderItem={({item: b}) => (
        <Pressable style={s.row} accessibilityRole="button" accessibilityState={{checked:b.read}}
          accessibilityLabel={`${b.id + 1}. ${b.title}, ${b.author}`}
          onPress={() => {b.read = !b.read; setFinished(n => n + (b.read ? 1 : -1));}}>
          <View style={[s.cover, {backgroundColor: colors[b.id % 4]}]}>
            <Text style={s.number}>{b.id + 1}</Text>
          </View>
          <View style={{flex: 1, gap: 4}}>
            <Text style={s.title}>{b.title}</Text>
            <Text style={s.author}>{b.author}</Text>
          </View>
          <Text style={[s.author, {fontWeight:'600', color: b.read ? teal : muted}]}>{b.read ? 'Read' : 'To read'}</Text>
        </Pressable>
      )} />
  </SafeAreaView>;
}

export default function App() {
  return <SafeAreaProvider><Shelf /></SafeAreaProvider>;
}

const s = StyleSheet.create({
  page: {flex: 1, paddingHorizontal: 20, paddingTop: 16, backgroundColor: '#F8FAF9', gap: 12},
  header: {flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between', height: 40},
  heading: {fontSize: 28, fontWeight:'700', color: ink},
  label: {fontSize: 15, fontWeight:'600', color: teal},
  search: {height: 50, paddingHorizontal: 14, fontSize: 16, borderWidth: 1, borderColor: '#74868A',
    borderRadius: 12, color: ink, backgroundColor: 'white'},
  filters: {flexDirection:'row', gap: 8},
  button: {height: 48, flex: 1, alignItems:'center', justifyContent:'center', borderRadius:12, backgroundColor:'#E2EEE9'},
  row: {height:80, flexDirection:'row', alignItems:'center', gap:14, paddingHorizontal:4},
  cover: {width:46, height:58, borderLeftWidth:5, borderLeftColor:ink, borderRadius:6, justifyContent:'center', alignItems:'center'},
  number: {fontSize:12, fontWeight:'600', color:'white'},
  title: {fontSize:17, fontWeight:'700', color:ink},
  author: {fontSize:14, color:muted},
});
