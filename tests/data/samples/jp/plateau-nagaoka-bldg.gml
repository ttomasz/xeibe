<?xml version='1.0' encoding='UTF-8'?>
<core:CityModel xmlns:brid="http://www.opengis.net/citygml/bridge/2.0" xmlns:tran="http://www.opengis.net/citygml/transportation/2.0" xmlns:frn="http://www.opengis.net/citygml/cityfurniture/2.0" xmlns:wtr="http://www.opengis.net/citygml/waterbody/2.0" xmlns:sch="http://www.ascc.net/xml/schematron" xmlns:veg="http://www.opengis.net/citygml/vegetation/2.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:tun="http://www.opengis.net/citygml/tunnel/2.0" xmlns:tex="http://www.opengis.net/citygml/texturedsurface/2.0" xmlns:gml="http://www.opengis.net/gml" xmlns:app="http://www.opengis.net/citygml/appearance/2.0" xmlns:gen="http://www.opengis.net/citygml/generics/2.0" xmlns:dem="http://www.opengis.net/citygml/relief/2.0" xmlns:luse="http://www.opengis.net/citygml/landuse/2.0" xmlns:uro="https://www.geospatial.jp/iur/uro/3.1" xmlns:xAL="urn:oasis:names:tc:ciq:xsdschema:xAL:2.0" xmlns:bldg="http://www.opengis.net/citygml/building/2.0" xmlns:smil20="http://www.w3.org/2001/SMIL20/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:smil20lang="http://www.w3.org/2001/SMIL20/Language" xmlns:pbase="http://www.opengis.net/citygml/profiles/base/2.0" xmlns:core="http://www.opengis.net/citygml/2.0" xmlns:grp="http://www.opengis.net/citygml/cityobjectgroup/2.0" xsi:schemaLocation="http://www.opengis.net/citygml/profiles/base/2.0 http://schemas.opengis.net/citygml/profiles/base/2.0/CityGML.xsd https://www.geospatial.jp/iur/uro/3.1 ../../schemas/iur/uro/3.1/urbanObject.xsd">
	<gml:boundedBy>
		<gml:Envelope srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
			<gml:lowerCorner>37.449885075142625 138.8497645614432 0</gml:lowerCorner>
			<gml:upperCorner>37.45842052258624 138.8626350582061 70.39</gml:upperCorner>
		</gml:Envelope>
	</gml:boundedBy>
	<core:cityObjectMember>
		<bldg:Building gml:id="bldg_ed730b2e-c5b6-4a90-bc33-e6cac18aebdc">
			<core:creationDate>2024-03-22</core:creationDate>
			<bldg:class codeSpace="../../codelists/Building_class.xml">3001</bldg:class>
			<bldg:usage codeSpace="../../codelists/Building_usage.xml">402</bldg:usage>
			<bldg:measuredHeight uom="m">8.3</bldg:measuredHeight>
			<bldg:storeysAboveGround>1</bldg:storeysAboveGround>
			<bldg:lod0RoofEdge>
				<gml:MultiSurface srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
					<gml:surfaceMember>
						<gml:Polygon>
							<gml:exterior>
								<gml:LinearRing>
									<gml:posList>37.45044657660035 138.85970981612428 0 37.45044831620172 138.85961194419917 0 37.45033317219569 138.85960653288896 0 37.45033281761099 138.8596342224452 0 37.45044657660035 138.85970981612428 0</gml:posList>
								</gml:LinearRing>
							</gml:exterior>
						</gml:Polygon>
					</gml:surfaceMember>
				</gml:MultiSurface>
			</bldg:lod0RoofEdge>
			<bldg:lod1Solid>
				<gml:Solid srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
					<gml:exterior>
						<gml:CompositeSurface>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.45044657660035 138.85970981612428 21.1 37.45033281761099 138.8596342224452 21.1 37.45033317219569 138.85960653288896 21.1 37.45044831620172 138.85961194419917 21.1 37.45044657660035 138.85970981612428 21.1</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.45044657660035 138.85970981612428 21.1 37.45044831620172 138.85961194419917 21.1 37.45044831620172 138.85961194419917 27.191000000000003 37.45044657660035 138.85970981612428 27.191000000000003 37.45044657660035 138.85970981612428 21.1</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.45044831620172 138.85961194419917 21.1 37.45033317219569 138.85960653288896 21.1 37.45033317219569 138.85960653288896 27.191000000000003 37.45044831620172 138.85961194419917 27.191000000000003 37.45044831620172 138.85961194419917 21.1</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.45033317219569 138.85960653288896 21.1 37.45033281761099 138.8596342224452 21.1 37.45033281761099 138.8596342224452 27.191000000000003 37.45033317219569 138.85960653288896 27.191000000000003 37.45033317219569 138.85960653288896 21.1</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.45033281761099 138.8596342224452 21.1 37.45044657660035 138.85970981612428 21.1 37.45044657660035 138.85970981612428 27.191000000000003 37.45033281761099 138.8596342224452 27.191000000000003 37.45033281761099 138.8596342224452 21.1</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.45044657660035 138.85970981612428 27.191000000000003 37.45044831620172 138.85961194419917 27.191000000000003 37.45033317219569 138.85960653288896 27.191000000000003 37.45033281761099 138.8596342224452 27.191000000000003 37.45044657660035 138.85970981612428 27.191000000000003</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
						</gml:CompositeSurface>
					</gml:exterior>
				</gml:Solid>
			</bldg:lod1Solid>
			<uro:bldgDataQualityAttribute>
				<uro:DataQualityAttribute>
					<uro:geometrySrcDescLod0 codeSpace="../../codelists/DataQualityAttribute_geometrySrcDesc.xml">000</uro:geometrySrcDescLod0>
					<uro:geometrySrcDescLod1 codeSpace="../../codelists/DataQualityAttribute_geometrySrcDesc.xml">000</uro:geometrySrcDescLod1>
					<uro:geometrySrcDescLod2 codeSpace="../../codelists/DataQualityAttribute_geometrySrcDesc.xml">999</uro:geometrySrcDescLod2>
					<uro:thematicSrcDesc codeSpace="../../codelists/DataQualityAttribute_thematicSrcDesc.xml">400</uro:thematicSrcDesc>
					<uro:thematicSrcDesc codeSpace="../../codelists/DataQualityAttribute_thematicSrcDesc.xml">000</uro:thematicSrcDesc>
					<uro:thematicSrcDesc codeSpace="../../codelists/DataQualityAttribute_thematicSrcDesc.xml">023</uro:thematicSrcDesc>
					<uro:thematicSrcDesc codeSpace="../../codelists/DataQualityAttribute_thematicSrcDesc.xml">201</uro:thematicSrcDesc>
					<uro:appearanceSrcDescLod1 codeSpace="../../codelists/DataQualityAttribute_appearanceSrcDesc.xml">99</uro:appearanceSrcDescLod1>
					<uro:appearanceSrcDescLod2 codeSpace="../../codelists/DataQualityAttribute_appearanceSrcDesc.xml">99</uro:appearanceSrcDescLod2>
					<uro:lod1HeightType codeSpace="../../codelists/DataQualityAttribute_lod1HeightType.xml">2</uro:lod1HeightType>
					<uro:publicSurveyDataQualityAttribute>
						<uro:PublicSurveyDataQualityAttribute>
							<uro:srcScaleLod0 codeSpace="../../codelists/PublicSurveyDataQualityAttribute_srcScale.xml">1</uro:srcScaleLod0>
							<uro:srcScaleLod1 codeSpace="../../codelists/PublicSurveyDataQualityAttribute_srcScale.xml">1</uro:srcScaleLod1>
							<uro:publicSurveySrcDescLod0 codeSpace="../../codelists/PublicSurveyDataQualityAttribute_publicSurveySrcDesc.xml">023</uro:publicSurveySrcDescLod0>
							<uro:publicSurveySrcDescLod1 codeSpace="../../codelists/PublicSurveyDataQualityAttribute_publicSurveySrcDesc.xml">023</uro:publicSurveySrcDescLod1>
						</uro:PublicSurveyDataQualityAttribute>
					</uro:publicSurveyDataQualityAttribute>
				</uro:DataQualityAttribute>
			</uro:bldgDataQualityAttribute>
			<uro:bldgDisasterRiskAttribute>
				<uro:RiverFloodingRiskAttribute>
					<uro:description codeSpace="../../codelists/RiverFloodingRiskAttribute_description.xml">2</uro:description>
					<uro:rank codeSpace="../../codelists/RiverFloodingRiskAttribute_rank.xml">2</uro:rank>
					<uro:depth uom="m">1.42</uro:depth>
					<uro:adminType codeSpace="../../codelists/RiverFloodingRiskAttribute_adminType.xml">1</uro:adminType>
					<uro:scale codeSpace="../../codelists/RiverFloodingRiskAttribute_scale.xml">1</uro:scale>
				</uro:RiverFloodingRiskAttribute>
			</uro:bldgDisasterRiskAttribute>
			<uro:bldgDisasterRiskAttribute>
				<uro:RiverFloodingRiskAttribute>
					<uro:description codeSpace="../../codelists/RiverFloodingRiskAttribute_description.xml">2</uro:description>
					<uro:rank codeSpace="../../codelists/RiverFloodingRiskAttribute_rank.xml">3</uro:rank>
					<uro:depth uom="m">3.887</uro:depth>
					<uro:adminType codeSpace="../../codelists/RiverFloodingRiskAttribute_adminType.xml">1</uro:adminType>
					<uro:scale codeSpace="../../codelists/RiverFloodingRiskAttribute_scale.xml">2</uro:scale>
					<uro:duration uom="hour">35</uro:duration>
				</uro:RiverFloodingRiskAttribute>
			</uro:bldgDisasterRiskAttribute>
			<uro:buildingDetailAttribute>
				<uro:BuildingDetailAttribute>
					<uro:buildingHeight uom="m">6</uro:buildingHeight>
					<uro:surveyYear>2022</uro:surveyYear>
				</uro:BuildingDetailAttribute>
			</uro:buildingDetailAttribute>
			<uro:buildingIDAttribute>
				<uro:BuildingIDAttribute>
					<uro:buildingID>15202-bldg-63576</uro:buildingID>
					<uro:prefecture codeSpace="../../codelists/Common_localPublicAuthorities.xml">15</uro:prefecture>
					<uro:city codeSpace="../../codelists/Common_localPublicAuthorities.xml">15202</uro:city>
				</uro:BuildingIDAttribute>
			</uro:buildingIDAttribute>
		</bldg:Building>
	</core:cityObjectMember><core:cityObjectMember>
		<bldg:Building gml:id="bldg_89f381c1-f084-4018-a314-7da61c524bc7">
			<core:creationDate>2024-03-22</core:creationDate>
			<bldg:class codeSpace="../../codelists/Building_class.xml">3001</bldg:class>
			<bldg:usage codeSpace="../../codelists/Building_usage.xml">411</bldg:usage>
			<bldg:measuredHeight uom="m">8</bldg:measuredHeight>
			<bldg:storeysAboveGround>2</bldg:storeysAboveGround>
			<bldg:lod0RoofEdge>
				<gml:MultiSurface srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
					<gml:surfaceMember>
						<gml:Polygon>
							<gml:exterior>
								<gml:LinearRing>
									<gml:posList>37.453108186880144 138.85023617007693 0 37.45307405706449 138.85038688295307 0 37.45310263837857 138.8503965220792 0 37.4531312197252 138.8504061499099 0 37.45315568950737 138.85029809454224 0 37.453158593020085 138.85028526789708 0 37.453171185755515 138.850280748915 0 37.453176142940514 138.8502590816073 0 37.45313910872027 138.85024659996944 0 37.45314328138498 138.8502281616626 0 37.45312362101546 138.85022153687228 0 37.453108186880144 138.85023617007693 0</gml:posList>
								</gml:LinearRing>
							</gml:exterior>
						</gml:Polygon>
					</gml:surfaceMember>
				</gml:MultiSurface>
			</bldg:lod0RoofEdge>
			<bldg:lod1Solid>
				<gml:Solid srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
					<gml:exterior>
						<gml:CompositeSurface>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.453108186880144 138.85023617007693 21.443 37.45312362101546 138.85022153687228 21.443 37.45314328138498 138.8502281616626 21.443 37.45313910872027 138.85024659996944 21.443 37.453176142940514 138.8502590816073 21.443 37.453171185755515 138.850280748915 21.443 37.453158593020085 138.85028526789708 21.443 37.45315568950737 138.85029809454224 21.443 37.4531312197252 138.8504061499099 21.443 37.45310263837857 138.8503965220792 21.443 37.45307405706449 138.85038688295307 21.443 37.453108186880144 138.85023617007693 21.443</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.453108186880144 138.85023617007693 21.443 37.45307405706449 138.85038688295307 21.443 37.45307405706449 138.85038688295307 28.516000000000002 37.453108186880144 138.85023617007693 28.516000000000002 37.453108186880144 138.85023617007693 21.443</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.45307405706449 138.85038688295307 21.443 37.45310263837857 138.8503965220792 21.443 37.45310263837857 138.8503965220792 28.516000000000002 37.45307405706449 138.85038688295307 28.516000000000002 37.45307405706449 138.85038688295307 21.443</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.45310263837857 138.8503965220792 21.443 37.4531312197252 138.8504061499099 21.443 37.4531312197252 138.8504061499099 28.516000000000002 37.45310263837857 138.8503965220792 28.516000000000002 37.45310263837857 138.8503965220792 21.443</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.4531312197252 138.8504061499099 21.443 37.45315568950737 138.85029809454224 21.443 37.45315568950737 138.85029809454224 28.516000000000002 37.4531312197252 138.8504061499099 28.516000000000002 37.4531312197252 138.8504061499099 21.443</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.45315568950737 138.85029809454224 21.443 37.453158593020085 138.85028526789708 21.443 37.453158593020085 138.85028526789708 28.516000000000002 37.45315568950737 138.85029809454224 28.516000000000002 37.45315568950737 138.85029809454224 21.443</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.453158593020085 138.85028526789708 21.443 37.453171185755515 138.850280748915 21.443 37.453171185755515 138.850280748915 28.516000000000002 37.453158593020085 138.85028526789708 28.516000000000002 37.453158593020085 138.85028526789708 21.443</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.453171185755515 138.850280748915 21.443 37.453176142940514 138.8502590816073 21.443 37.453176142940514 138.8502590816073 28.516000000000002 37.453171185755515 138.850280748915 28.516000000000002 37.453171185755515 138.850280748915 21.443</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.453176142940514 138.8502590816073 21.443 37.45313910872027 138.85024659996944 21.443 37.45313910872027 138.85024659996944 28.516000000000002 37.453176142940514 138.8502590816073 28.516000000000002 37.453176142940514 138.8502590816073 21.443</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.45313910872027 138.85024659996944 21.443 37.45314328138498 138.8502281616626 21.443 37.45314328138498 138.8502281616626 28.516000000000002 37.45313910872027 138.85024659996944 28.516000000000002 37.45313910872027 138.85024659996944 21.443</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.45314328138498 138.8502281616626 21.443 37.45312362101546 138.85022153687228 21.443 37.45312362101546 138.85022153687228 28.516000000000002 37.45314328138498 138.8502281616626 28.516000000000002 37.45314328138498 138.8502281616626 21.443</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.45312362101546 138.85022153687228 21.443 37.453108186880144 138.85023617007693 21.443 37.453108186880144 138.85023617007693 28.516000000000002 37.45312362101546 138.85022153687228 28.516000000000002 37.45312362101546 138.85022153687228 21.443</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
							<gml:surfaceMember>
								<gml:Polygon>
									<gml:exterior>
										<gml:LinearRing>
											<gml:posList>37.453108186880144 138.85023617007693 28.516000000000002 37.45307405706449 138.85038688295307 28.516000000000002 37.45310263837857 138.8503965220792 28.516000000000002 37.4531312197252 138.8504061499099 28.516000000000002 37.45315568950737 138.85029809454224 28.516000000000002 37.453158593020085 138.85028526789708 28.516000000000002 37.453171185755515 138.850280748915 28.516000000000002 37.453176142940514 138.8502590816073 28.516000000000002 37.45313910872027 138.85024659996944 28.516000000000002 37.45314328138498 138.8502281616626 28.516000000000002 37.45312362101546 138.85022153687228 28.516000000000002 37.453108186880144 138.85023617007693 28.516000000000002</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
						</gml:CompositeSurface>
					</gml:exterior>
				</gml:Solid>
			</bldg:lod1Solid>
			<bldg:lod2Solid>
				<gml:Solid srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
					<gml:exterior>
						<gml:CompositeSurface>
							<gml:surfaceMember xlink:href="#UUID_f7b703e3-fb0b-42f6-abdb-2fbf404ba04e"/>
							<gml:surfaceMember xlink:href="#UUID_bf6f65ec-f4bf-49af-b00d-a48d247e67a4"/>
							<gml:surfaceMember xlink:href="#UUID_3fdf65cc-a14b-41fc-b6a6-c8a7f23499a3"/>
							<gml:surfaceMember xlink:href="#UUID_15b55e97-0350-4385-9126-52f021a774f6"/>
							<gml:surfaceMember xlink:href="#UUID_30e3e419-2e4e-4cb0-8977-72b64ba57f6b"/>
							<gml:surfaceMember xlink:href="#UUID_b71c61b4-5bb3-4025-b567-300fc8bb17f2"/>
							<gml:surfaceMember xlink:href="#UUID_14c78a3c-2914-4dbf-b53b-504014825723"/>
							<gml:surfaceMember xlink:href="#UUID_6b78ed97-0a10-4972-b65a-0d20d2ed82de"/>
							<gml:surfaceMember xlink:href="#UUID_9e2f99ee-c7d5-4d2f-bfc6-410aa0733f9b"/>
							<gml:surfaceMember xlink:href="#UUID_4afcf70e-729b-4b51-8664-ffd1b50730d4"/>
							<gml:surfaceMember xlink:href="#UUID_851c1769-cab4-4855-974f-fcb5202d584d"/>
							<gml:surfaceMember xlink:href="#UUID_34452a6a-be33-4c59-bb54-4335cfc77ec8"/>
							<gml:surfaceMember xlink:href="#UUID_6b0a74ed-56cb-4a04-a067-8277defb9ebc"/>
							<gml:surfaceMember xlink:href="#UUID_b5a75667-4fe3-4cc8-80f6-9ee65fc345d1"/>
							<gml:surfaceMember xlink:href="#UUID_5ab2ba93-8e9d-45dd-82ac-044631b2ea9e"/>
							<gml:surfaceMember xlink:href="#UUID_c7447cb3-02c9-47a1-940a-71575c497208"/>
						</gml:CompositeSurface>
					</gml:exterior>
				</gml:Solid>
			</bldg:lod2Solid>
			<bldg:boundedBy>
				<bldg:GroundSurface>
					<bldg:lod2MultiSurface>
						<gml:MultiSurface srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
							<gml:surfaceMember>
								<gml:Polygon gml:id="UUID_c7447cb3-02c9-47a1-940a-71575c497208">
									<gml:exterior>
										<gml:LinearRing gml:id="UUID_a9a73a8f-ea25-4bc9-8c78-57d76008096e">
											<gml:posList>37.45312362101546 138.85022153687225 21.25 37.453143281384975 138.8502281616626 21.25 37.45313910872027 138.85024659996944 21.25 37.453176142940514 138.8502590816073 21.25 37.453171185755515 138.850280748915 21.25 37.45315859302008 138.85028526789708 21.25 37.45313121972521 138.8504061499099 21.25 37.45307405706449 138.85038688295307 21.25 37.45310818688015 138.85023617007693 21.25 37.45312362101546 138.85022153687225 21.25</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
						</gml:MultiSurface>
					</bldg:lod2MultiSurface>
				</bldg:GroundSurface>
			</bldg:boundedBy>
			<bldg:boundedBy>
				<bldg:RoofSurface>
					<bldg:lod2MultiSurface>
						<gml:MultiSurface srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
							<gml:surfaceMember>
								<gml:Polygon gml:id="UUID_15b55e97-0350-4385-9126-52f021a774f6">
									<gml:exterior>
										<gml:LinearRing gml:id="UUID_32258e64-424a-420b-ade3-493301ef167d">
											<gml:posList>37.453143281384975 138.8502281616626 23.79 37.45312362101546 138.85022153687225 23.79 37.45310818688015 138.85023617007693 24.67 37.45313910872027 138.85024659996944 24.67 37.453143281384975 138.8502281616626 23.79</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
						</gml:MultiSurface>
					</bldg:lod2MultiSurface>
				</bldg:RoofSurface>
			</bldg:boundedBy>
			<bldg:boundedBy>
				<bldg:RoofSurface>
					<bldg:lod2MultiSurface>
						<gml:MultiSurface srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
							<gml:surfaceMember>
								<gml:Polygon gml:id="UUID_f7b703e3-fb0b-42f6-abdb-2fbf404ba04e">
									<gml:exterior>
										<gml:LinearRing gml:id="UUID_d9e00632-4200-434f-b2e3-a24f3c36c221">
											<gml:posList>37.45310263837857 138.8503965220792 29.284 37.45312710818536 138.8502884554465 29.284 37.45309853583976 138.85027882770305 28.196 37.45307405706449 138.85038688295307 28.196 37.45310263837857 138.8503965220792 29.284</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
						</gml:MultiSurface>
					</bldg:lod2MultiSurface>
				</bldg:RoofSurface>
			</bldg:boundedBy>
			<bldg:boundedBy>
				<bldg:RoofSurface>
					<bldg:lod2MultiSurface>
						<gml:MultiSurface srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
							<gml:surfaceMember>
								<gml:Polygon gml:id="UUID_30e3e419-2e4e-4cb0-8977-72b64ba57f6b">
									<gml:exterior>
										<gml:LinearRing gml:id="UUID_4cacd05a-f4de-49f3-a063-ae352ef3a5cd">
											<gml:posList>37.45312710818536 138.8502884554465 26.32 37.45315568950737 138.85029809454224 24.99 37.45315859302008 138.85028526789708 24.99 37.453171185755515 138.850280748915 24.49 37.453176142940514 138.8502590816073 24.49 37.45313679520572 138.85024582057918 26.32 37.45312710818536 138.8502884554465 26.32</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
						</gml:MultiSurface>
					</bldg:lod2MultiSurface>
				</bldg:RoofSurface>
			</bldg:boundedBy>
			<bldg:boundedBy>
				<bldg:RoofSurface>
					<bldg:lod2MultiSurface>
						<gml:MultiSurface srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
							<gml:surfaceMember>
								<gml:Polygon gml:id="UUID_bf6f65ec-f4bf-49af-b00d-a48d247e67a4">
									<gml:exterior>
										<gml:LinearRing gml:id="UUID_d994addd-3e5f-4c05-802b-7357bba07a4e">
											<gml:posList>37.45313121972521 138.8504061499099 28.196 37.45315568950737 138.85029809454224 28.196 37.45312710818536 138.8502884554465 29.284 37.45310263837857 138.8503965220792 29.284 37.45313121972521 138.8504061499099 28.196</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
						</gml:MultiSurface>
					</bldg:lod2MultiSurface>
				</bldg:RoofSurface>
			</bldg:boundedBy>
			<bldg:boundedBy>
				<bldg:RoofSurface>
					<bldg:lod2MultiSurface>
						<gml:MultiSurface srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
							<gml:surfaceMember>
								<gml:Polygon gml:id="UUID_3fdf65cc-a14b-41fc-b6a6-c8a7f23499a3">
									<gml:exterior>
										<gml:LinearRing gml:id="UUID_1e98885b-500f-40b0-b251-b4b797891da5">
											<gml:posList>37.45312710818536 138.8502884554465 26.32 37.45313679520572 138.85024582057918 26.32 37.45310818688015 138.85023617007693 24.99 37.45309853583976 138.85027882770305 24.99 37.45312710818536 138.8502884554465 26.32</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
						</gml:MultiSurface>
					</bldg:lod2MultiSurface>
				</bldg:RoofSurface>
			</bldg:boundedBy>
			<bldg:boundedBy>
				<bldg:WallSurface>
					<bldg:lod2MultiSurface>
						<gml:MultiSurface srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
							<gml:surfaceMember>
								<gml:Polygon gml:id="UUID_b5a75667-4fe3-4cc8-80f6-9ee65fc345d1">
									<gml:exterior>
										<gml:LinearRing gml:id="UUID_bf82e5e8-dd53-4cd7-b084-83d4cf946714">
											<gml:posList>37.45309853583976 138.85027882770305 28.196 37.45312710818536 138.8502884554465 29.284 37.45315568950737 138.85029809454224 28.196 37.45315568950737 138.85029809454224 24.99 37.45312710818536 138.8502884554465 26.32 37.45309853583976 138.85027882770305 24.99 37.45309853583976 138.85027882770305 28.196</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
						</gml:MultiSurface>
					</bldg:lod2MultiSurface>
				</bldg:WallSurface>
			</bldg:boundedBy>
			<bldg:boundedBy>
				<bldg:WallSurface>
					<bldg:lod2MultiSurface>
						<gml:MultiSurface srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
							<gml:surfaceMember>
								<gml:Polygon gml:id="UUID_34452a6a-be33-4c59-bb54-4335cfc77ec8">
									<gml:exterior>
										<gml:LinearRing gml:id="UUID_3e75d8fd-dbce-4334-af3e-3390c4becb04">
											<gml:posList>37.45313121972521 138.8504061499099 21.25 37.45313121972521 138.8504061499099 28.196 37.45310263837857 138.8503965220792 29.284 37.45307405706449 138.85038688295307 28.196 37.45307405706449 138.85038688295307 21.25 37.45313121972521 138.8504061499099 21.25</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
						</gml:MultiSurface>
					</bldg:lod2MultiSurface>
				</bldg:WallSurface>
			</bldg:boundedBy>
			<bldg:boundedBy>
				<bldg:WallSurface>
					<bldg:lod2MultiSurface>
						<gml:MultiSurface srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
							<gml:surfaceMember>
								<gml:Polygon gml:id="UUID_9e2f99ee-c7d5-4d2f-bfc6-410aa0733f9b">
									<gml:exterior>
										<gml:LinearRing gml:id="UUID_046d80de-7f40-489a-8cf3-3bbdf9932a01">
											<gml:posList>37.453171185755515 138.850280748915 24.49 37.45315859302008 138.85028526789708 24.99 37.45315859302008 138.85028526789708 21.25 37.453171185755515 138.850280748915 21.25 37.453171185755515 138.850280748915 24.49</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
						</gml:MultiSurface>
					</bldg:lod2MultiSurface>
				</bldg:WallSurface>
			</bldg:boundedBy>
			<bldg:boundedBy>
				<bldg:WallSurface>
					<bldg:lod2MultiSurface>
						<gml:MultiSurface srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
							<gml:surfaceMember>
								<gml:Polygon gml:id="UUID_b71c61b4-5bb3-4025-b567-300fc8bb17f2">
									<gml:exterior>
										<gml:LinearRing gml:id="UUID_50f0b81e-138b-4136-b9c3-6739c9da5d1b">
											<gml:posList>37.453143281384975 138.8502281616626 23.79 37.45313910872027 138.85024659996944 24.67 37.45313910872027 138.85024659996944 21.25 37.453143281384975 138.8502281616626 21.25 37.453143281384975 138.8502281616626 23.79</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
						</gml:MultiSurface>
					</bldg:lod2MultiSurface>
				</bldg:WallSurface>
			</bldg:boundedBy>
			<bldg:boundedBy>
				<bldg:WallSurface>
					<bldg:lod2MultiSurface>
						<gml:MultiSurface srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
							<gml:surfaceMember>
								<gml:Polygon gml:id="UUID_4afcf70e-729b-4b51-8664-ffd1b50730d4">
									<gml:exterior>
										<gml:LinearRing gml:id="UUID_d884950a-1f4e-495c-aebf-f005bf06b04f">
											<gml:posList>37.453176142940514 138.8502590816073 24.49 37.453171185755515 138.850280748915 24.49 37.453171185755515 138.850280748915 21.25 37.453176142940514 138.8502590816073 21.25 37.453176142940514 138.8502590816073 24.49</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
						</gml:MultiSurface>
					</bldg:lod2MultiSurface>
				</bldg:WallSurface>
			</bldg:boundedBy>
			<bldg:boundedBy>
				<bldg:WallSurface>
					<bldg:lod2MultiSurface>
						<gml:MultiSurface srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
							<gml:surfaceMember>
								<gml:Polygon gml:id="UUID_6b0a74ed-56cb-4a04-a067-8277defb9ebc">
									<gml:exterior>
										<gml:LinearRing gml:id="UUID_69af6b4d-f9d2-4243-9b63-03a154e2be17">
											<gml:posList>37.45315859302008 138.85028526789708 21.25 37.45315859302008 138.85028526789708 24.99 37.45315568950737 138.85029809454224 24.99 37.45315568950737 138.85029809454224 28.196 37.45313121972521 138.8504061499099 28.196 37.45313121972521 138.8504061499099 21.25 37.45315859302008 138.85028526789708 21.25</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
						</gml:MultiSurface>
					</bldg:lod2MultiSurface>
				</bldg:WallSurface>
			</bldg:boundedBy>
			<bldg:boundedBy>
				<bldg:WallSurface>
					<bldg:lod2MultiSurface>
						<gml:MultiSurface srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
							<gml:surfaceMember>
								<gml:Polygon gml:id="UUID_851c1769-cab4-4855-974f-fcb5202d584d">
									<gml:exterior>
										<gml:LinearRing gml:id="UUID_8e848f63-2c54-471f-9d1a-441fb5631c87">
											<gml:posList>37.45307405706449 138.85038688295307 21.25 37.45307405706449 138.85038688295307 28.196 37.45309853583976 138.85027882770305 28.196 37.45309853583976 138.85027882770305 24.99 37.45310818688015 138.85023617007693 24.99 37.45310818688015 138.85023617007693 24.67 37.45310818688015 138.85023617007693 21.25 37.45307405706449 138.85038688295307 21.25</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
						</gml:MultiSurface>
					</bldg:lod2MultiSurface>
				</bldg:WallSurface>
			</bldg:boundedBy>
			<bldg:boundedBy>
				<bldg:WallSurface>
					<bldg:lod2MultiSurface>
						<gml:MultiSurface srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
							<gml:surfaceMember>
								<gml:Polygon gml:id="UUID_14c78a3c-2914-4dbf-b53b-504014825723">
									<gml:exterior>
										<gml:LinearRing gml:id="UUID_9d07bdf7-b450-4512-bd0f-49ec1acc3acf">
											<gml:posList>37.45312362101546 138.85022153687225 23.79 37.453143281384975 138.8502281616626 23.79 37.453143281384975 138.8502281616626 21.25 37.45312362101546 138.85022153687225 21.25 37.45312362101546 138.85022153687225 23.79</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
						</gml:MultiSurface>
					</bldg:lod2MultiSurface>
				</bldg:WallSurface>
			</bldg:boundedBy>
			<bldg:boundedBy>
				<bldg:WallSurface>
					<bldg:lod2MultiSurface>
						<gml:MultiSurface srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
							<gml:surfaceMember>
								<gml:Polygon gml:id="UUID_5ab2ba93-8e9d-45dd-82ac-044631b2ea9e">
									<gml:exterior>
										<gml:LinearRing gml:id="UUID_d04aa517-e8e0-4c80-ba98-141993062bc9">
											<gml:posList>37.45310818688015 138.85023617007693 24.67 37.45310818688015 138.85023617007693 24.99 37.45313679520572 138.85024582057918 26.32 37.453176142940514 138.8502590816073 24.49 37.453176142940514 138.8502590816073 21.25 37.45313910872027 138.85024659996944 21.25 37.45313910872027 138.85024659996944 24.67 37.45310818688015 138.85023617007693 24.67</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
						</gml:MultiSurface>
					</bldg:lod2MultiSurface>
				</bldg:WallSurface>
			</bldg:boundedBy>
			<bldg:boundedBy>
				<bldg:WallSurface>
					<bldg:lod2MultiSurface>
						<gml:MultiSurface srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
							<gml:surfaceMember>
								<gml:Polygon gml:id="UUID_6b78ed97-0a10-4972-b65a-0d20d2ed82de">
									<gml:exterior>
										<gml:LinearRing gml:id="UUID_4e4b897d-8980-457a-9131-b16fcde5eacf">
											<gml:posList>37.45310818688015 138.85023617007693 24.67 37.45312362101546 138.85022153687225 23.79 37.45312362101546 138.85022153687225 21.25 37.45310818688015 138.85023617007693 21.25 37.45310818688015 138.85023617007693 24.67</gml:posList>
										</gml:LinearRing>
									</gml:exterior>
								</gml:Polygon>
							</gml:surfaceMember>
						</gml:MultiSurface>
					</bldg:lod2MultiSurface>
				</bldg:WallSurface>
			</bldg:boundedBy>
			<uro:bldgDataQualityAttribute>
				<uro:DataQualityAttribute>
					<uro:geometrySrcDescLod0 codeSpace="../../codelists/DataQualityAttribute_geometrySrcDesc.xml">000</uro:geometrySrcDescLod0>
					<uro:geometrySrcDescLod1 codeSpace="../../codelists/DataQualityAttribute_geometrySrcDesc.xml">000</uro:geometrySrcDescLod1>
					<uro:geometrySrcDescLod2 codeSpace="../../codelists/DataQualityAttribute_geometrySrcDesc.xml">000</uro:geometrySrcDescLod2>
					<uro:thematicSrcDesc codeSpace="../../codelists/DataQualityAttribute_thematicSrcDesc.xml">400</uro:thematicSrcDesc>
					<uro:thematicSrcDesc codeSpace="../../codelists/DataQualityAttribute_thematicSrcDesc.xml">000</uro:thematicSrcDesc>
					<uro:thematicSrcDesc codeSpace="../../codelists/DataQualityAttribute_thematicSrcDesc.xml">023</uro:thematicSrcDesc>
					<uro:thematicSrcDesc codeSpace="../../codelists/DataQualityAttribute_thematicSrcDesc.xml">201</uro:thematicSrcDesc>
					<uro:appearanceSrcDescLod1 codeSpace="../../codelists/DataQualityAttribute_appearanceSrcDesc.xml">99</uro:appearanceSrcDescLod1>
					<uro:appearanceSrcDescLod2 codeSpace="../../codelists/DataQualityAttribute_appearanceSrcDesc.xml">1</uro:appearanceSrcDescLod2>
					<uro:lodType codeSpace="../../codelists/Building_lodType.xml">2.0</uro:lodType>
					<uro:lod1HeightType codeSpace="../../codelists/DataQualityAttribute_lod1HeightType.xml">2</uro:lod1HeightType>
					<uro:publicSurveyDataQualityAttribute>
						<uro:PublicSurveyDataQualityAttribute>
							<uro:srcScaleLod0 codeSpace="../../codelists/PublicSurveyDataQualityAttribute_srcScale.xml">2</uro:srcScaleLod0>
							<uro:srcScaleLod1 codeSpace="../../codelists/PublicSurveyDataQualityAttribute_srcScale.xml">2</uro:srcScaleLod1>
							<uro:srcScaleLod2 codeSpace="../../codelists/PublicSurveyDataQualityAttribute_srcScale.xml">2</uro:srcScaleLod2>
							<uro:publicSurveySrcDescLod0 codeSpace="../../codelists/PublicSurveyDataQualityAttribute_publicSurveySrcDesc.xml">003</uro:publicSurveySrcDescLod0>
							<uro:publicSurveySrcDescLod1 codeSpace="../../codelists/PublicSurveyDataQualityAttribute_publicSurveySrcDesc.xml">003</uro:publicSurveySrcDescLod1>
							<uro:publicSurveySrcDescLod2 codeSpace="../../codelists/PublicSurveyDataQualityAttribute_publicSurveySrcDesc.xml">003</uro:publicSurveySrcDescLod2>
						</uro:PublicSurveyDataQualityAttribute>
					</uro:publicSurveyDataQualityAttribute>
				</uro:DataQualityAttribute>
			</uro:bldgDataQualityAttribute>
			<uro:bldgDisasterRiskAttribute>
				<uro:RiverFloodingRiskAttribute>
					<uro:description codeSpace="../../codelists/RiverFloodingRiskAttribute_description.xml">2</uro:description>
					<uro:rank codeSpace="../../codelists/RiverFloodingRiskAttribute_rank.xml">2</uro:rank>
					<uro:depth uom="m">0.78</uro:depth>
					<uro:adminType codeSpace="../../codelists/RiverFloodingRiskAttribute_adminType.xml">1</uro:adminType>
					<uro:scale codeSpace="../../codelists/RiverFloodingRiskAttribute_scale.xml">1</uro:scale>
				</uro:RiverFloodingRiskAttribute>
			</uro:bldgDisasterRiskAttribute>
			<uro:bldgDisasterRiskAttribute>
				<uro:RiverFloodingRiskAttribute>
					<uro:description codeSpace="../../codelists/RiverFloodingRiskAttribute_description.xml">2</uro:description>
					<uro:rank codeSpace="../../codelists/RiverFloodingRiskAttribute_rank.xml">3</uro:rank>
					<uro:depth uom="m">3.527</uro:depth>
					<uro:adminType codeSpace="../../codelists/RiverFloodingRiskAttribute_adminType.xml">1</uro:adminType>
					<uro:scale codeSpace="../../codelists/RiverFloodingRiskAttribute_scale.xml">2</uro:scale>
					<uro:duration uom="hour">33</uro:duration>
				</uro:RiverFloodingRiskAttribute>
			</uro:bldgDisasterRiskAttribute>
			<uro:buildingDetailAttribute>
				<uro:BuildingDetailAttribute>
					<uro:buildingHeight uom="m">6.5</uro:buildingHeight>
					<uro:surveyYear>2022</uro:surveyYear>
				</uro:BuildingDetailAttribute>
			</uro:buildingDetailAttribute>
			<uro:buildingIDAttribute>
				<uro:BuildingIDAttribute>
					<uro:buildingID>15202-bldg-68868</uro:buildingID>
					<uro:prefecture codeSpace="../../codelists/Common_localPublicAuthorities.xml">15</uro:prefecture>
					<uro:city codeSpace="../../codelists/Common_localPublicAuthorities.xml">15202</uro:city>
				</uro:BuildingIDAttribute>
			</uro:buildingIDAttribute>
		</bldg:Building>
	</core:cityObjectMember></core:CityModel>