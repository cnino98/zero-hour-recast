// Case identifiers are stable fixture records; inputs remain independent of Rust.
enum HierarchyCase {
 CASE_BASIC_SEARCH=0,
 CASE_RETAINED_BOUNDARIES=1,
 CASE_CLOSEST_REACHABLE=2,
 CASE_CLOSEST_RETAINED_BOUNDARY=3,
 CASE_STALE_RETAINED_COSTS=4,
 CASE_SAME_ZONE=5,
 CASE_ZERO_DESTINATION=6,
 CASE_SINGLE_INFO_BUDGET=7,
 CASE_TWO_INFO_WITH_RETAINED=8,
 CASE_BRIDGE_RETAINED_ENTRY=9,
 CASE_START_ON_BRIDGE=10,
 CASE_BRIDGE_RETAINED_LIMITED_BUDGET=11,
 CASE_BRIDGE_LIMITED_BUDGET=12,
 CASE_SHIFTED_RETAINED_INDEX=13,
 CASE_PINCHED_BOUNDARY=14,
 CASE_CLIPPED_LOGICAL_EXTENT=15,
 CASE_DESTINATION_ON_BRIDGE=16,
 CASE_DISCONNECTED_ZONES=17,
 CASE_COUNT
};
static void existing(Pathfinder& finder,int x,int y,int indexedX,int indexedY,unsigned cost=0,unsigned total=0){
 auto& cell=finder.ground[x][y];cell.retained=true;cell.m_info=&cell.storage;
 cell.storage.m_pos={indexedX,indexedY};cell.storage.m_costSoFar=cost;cell.storage.m_totalCost=total;
}
int main(){
 for(int mode=0;mode<CASE_COUNT;++mode){
  Pathfinder finder;PathfindCell::cleanup.clear();PathfindCell::available=TEST_INFO_CAPACITY;
  Coord3D from{55,55,0},to{255,55,0};bool closest=mode==CASE_CLOSEST_REACHABLE||mode==CASE_CLOSEST_RETAINED_BOUNDARY;
  if(mode==CASE_RETAINED_BOUNDARIES||mode==CASE_STALE_RETAINED_COSTS||mode==CASE_SHIFTED_RETAINED_INDEX||mode==CASE_PINCHED_BOUNDARY||mode==CASE_CLIPPED_LOGICAL_EXTENT){existing(finder,9,5,9,5);existing(finder,19,5,19,5);}
  if(mode==CASE_CLOSEST_RETAINED_BOUNDARY||mode==CASE_TWO_INFO_WITH_RETAINED)existing(finder,9,5,9,5);
  if(mode==CASE_STALE_RETAINED_COSTS)existing(finder,10,5,12,6,77,999);
  if(mode==CASE_SAME_ZONE)to.x=85;
  if(mode==CASE_ZERO_DESTINATION)to={0,0,0};
  if(mode==CASE_SINGLE_INFO_BUDGET)PathfindCell::available=1;
  if(mode==CASE_TWO_INFO_WITH_RETAINED)PathfindCell::available=2;
  if(mode==CASE_BRIDGE_RETAINED_ENTRY||mode==CASE_START_ON_BRIDGE||mode==CASE_BRIDGE_RETAINED_LIMITED_BUDGET||mode==CASE_BRIDGE_LIMITED_BUDGET||mode==CASE_DESTINATION_ON_BRIDGE){
   from={25,55,0};to={295,55,0};finder.m_layers[2]={true,false,4,{5,5},{25,5}};
   finder.m_zoneManager.bridge={{0,0},{2,0}};
   if(mode==CASE_BRIDGE_RETAINED_ENTRY)existing(finder,5,5,5,5,700,999);
   if(mode==CASE_START_ON_BRIDGE)from={155,55,10};
   if(mode==CASE_BRIDGE_RETAINED_LIMITED_BUDGET){existing(finder,5,5,5,5,700,999);PathfindCell::available=2;}
   if(mode==CASE_BRIDGE_LIMITED_BUDGET)PathfindCell::available=2;
   if(mode==CASE_DESTINATION_ON_BRIDGE)to={155,55,10};
  }
  if(mode==CASE_SHIFTED_RETAINED_INDEX)existing(finder,9,5,8,4,1234,420);
  if(mode==CASE_PINCHED_BOUNDARY)finder.ground[9][5].pinched=true;
  if(mode==CASE_CLIPPED_LOGICAL_EXTENT)finder.logical.hi.y=4;
  if(mode==CASE_DISCONNECTED_ZONES)finder.m_zoneManager.disconnected=true;
  auto* path=finder.internal_findHierarchicalPath(true,1,&from,&to,false,closest);
  std::cout<<mode<<' '<<(path!=nullptr)<<' '<<finder.m_cumulativeCellsAllocated<<'\n';
  std::cout<<finder.m_zoneManager.passable.size();for(auto [x,y]:finder.m_zoneManager.passable)std::cout<<' '<<x<<' '<<y;std::cout<<'\n';
  std::cout<<PathfindCell::cleanup.size();for(auto& [key,info]:PathfindCell::cleanup){auto [layer,x,y]=key;std::cout<<' '<<layer<<' '<<x<<' '<<y<<' '<<info.m_pos.x<<' '<<info.m_pos.y<<' '<<info.m_costSoFar<<' '<<info.m_totalCost;}std::cout<<'\n';
  std::map<Key,Info> leaked;for(auto& column:finder.ground)for(auto& cell:column)if(cell.m_info&&!cell.retained&&!PathfindCell::cleanup.contains(cell.key()))leaked[cell.key()]=*cell.m_info;
  for(auto& column:finder.upper)for(auto& cell:column)if(cell.m_info&&!cell.retained&&!PathfindCell::cleanup.contains(cell.key()))leaked[cell.key()]=*cell.m_info;
  std::cout<<leaked.size();for(auto& [key,info]:leaked){auto [layer,x,y]=key;std::cout<<' '<<layer<<' '<<x<<' '<<y<<' '<<info.m_pos.x<<' '<<info.m_pos.y<<' '<<info.m_costSoFar<<' '<<info.m_totalCost;}std::cout<<'\n';delete path;
 }
}
