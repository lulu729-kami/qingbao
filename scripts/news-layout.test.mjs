import assert from 'node:assert/strict';
import test from 'node:test';
import { filterNews, groupNews } from '../src/lib/news-layout.js';
const sources=[{id:1,folder:'AI'},{id:2,folder:'新闻'}];
const now=new Date(2026,11,2,12).getTime();
const items=[{id:1,subscriptionId:1,sourceTitle:'A',publishedAt:now/1000-60},{id:2,subscriptionId:2,sourceTitle:'B',publishedAt:now/1000-5*86400},{id:3,subscriptionId:1,sourceTitle:'A',publishedAt:0}];
test('topic, time and source filters combine without dropping undated records by default',()=>{
 assert.deepEqual(filterNews(items,sources,{topic:'AI'}).map(x=>x.id),[1,3]);
 assert.deepEqual(filterNews(items,sources,{days:1,now}).map(x=>x.id),[1]);
 assert.deepEqual(filterNews(items,sources,{sourceId:2}).map(x=>x.id),[2]);
 assert.deepEqual(filterNews(items,sources,{topic:'AI',days:1,now}).map(x=>x.id),[1]);
 assert.deepEqual(filterNews(items,sources,{order:'oldest'}).map(x=>x.id),[3,2,1]);
 assert.equal(items[0].id,1);
});
test('date sections use local calendar dates and explicitly group undated entries',()=>{
 const groups=groupNews([items[0],{...items[0],id:4},items[2]]);
 assert.equal(groups.length,2);assert.equal(groups[0].entries.length,2);assert.equal(groups[1].key,'undated');
});
test('filterNews deduplicates repeated titles and urls across sources',()=>{
 const dupes=[
  {id:10,subscriptionId:1,sourceTitle:'央视新闻 时政国内',title:'习近平会见德国总理默茨',url:'https://news.cctv.com/1',publishedAt:now/1000-10},
  {id:11,subscriptionId:2,sourceTitle:'央视新闻 重要新闻',title:' 习近平会见德国总理默茨 ',url:'https://news.cctv.com/1#top',publishedAt:now/1000-20},
  {id:12,subscriptionId:2,sourceTitle:'央视新闻 重要新闻',title:'另一条新闻',url:'https://news.cctv.com/2',publishedAt:now/1000-30},
 ];
 assert.deepEqual(filterNews(dupes,sources).map(x=>x.id),[10,12]);
});
