// SPDX-License-Identifier: MIT
// Path C (spec 12.1): the mesh components hold the GLB's own triangles.
// Nothing is derived from profiles or parameters. Collision is not made from
// these meshes (12.1).

#include "ArchVizLoadCommon.h"
#include "ArchVizModel.h"
#include "ArchVizRuntime.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/StaticMesh.h"
#include "GameFramework/Actor.h"
#include "StaticMeshResources.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "ProceduralMeshComponent.h"

namespace ArchViz
{
	namespace
	{
		/** Section `Section`: `Part`'s triangles with a vertex per corner, so faces shade flat. */
		void FillSection(UProceduralMeshComponent& Component, int32 Section, const FMesh& Mesh, const FMeshPart& Part)
		{
			TArray<FVector> Positions, Normals;
			TArray<int32> Triangles;
			for (int32 I = Part.First; I + 2 < Part.First + Part.Num; I += 3)
			{
				const FVector A = Mesh.Positions[Mesh.Indices[I]];
				const FVector B = Mesh.Positions[Mesh.Indices[I + 1]];
				const FVector C = Mesh.Positions[Mesh.Indices[I + 2]];
				// UE's front faces have the right-hand normal pointing inward.
				const FVector Normal = -FVector::CrossProduct(B - A, C - A).GetSafeNormal();
				for (const FVector& Corner : { A, B, C })
				{
					Triangles.Add(Positions.Add(Corner));
					Normals.Add(Normal);
				}
			}
			Component.CreateMeshSection_LinearColor(Section, Positions, Triangles, Normals,
				TArray<FVector2D>(), TArray<FLinearColor>(), TArray<FProcMeshTangent>(), false);
		}

		/**
		 * A wall's mesh names its faces and gets a section for each part, so
		 * each takes its own material (T-584); any other mesh is one section.
		 * A section takes its face's material, else the first slot by name.
		 * False when the master material is missing.
		 */
		bool FillMesh(UProceduralMeshComponent& Component, const FElement& Element, const FMesh& Mesh,
			FLoadResult& Out)
		{
			TArray<FString> Slots;
			Element.MaterialSlots.GetKeys(Slots);
			Slots.Sort();
			const FString First = Slots.IsEmpty() ? FString() : Element.MaterialSlots[Slots[0]];
			if (!Mesh.Parts.ContainsByPredicate([](const FMeshPart& Part) { return !Part.Face.IsEmpty(); }))
			{
				FillSection(Component, 0, Mesh, FMeshPart{ FString(), 0, Mesh.Indices.Num() });
				return Out.Materials->Apply(Component, First);
			}
			TArray<FString>& Faces = Out.Faces.Add(Element.Id);
			for (const FMeshPart& Part : Mesh.Parts)
			{
				const int32 Section = Faces.Add(Part.Face);
				FillSection(Component, Section, Mesh, Part);
				const FString* Id = Element.MaterialSlots.Find(Part.Face);
				if (!Out.Materials->ApplySection(Component, Section, Id ? *Id : First))
				{
					return false;
				}
			}
			return true;
		}

		/**
		 * Shows each section whose slot the element gives a material in that
		 * material (T-557). Glass sections cast no shadow, so sun and sky
		 * light come through; the file's other users name the same slots.
		 */
		void ApplySlots(UStaticMeshComponent& Component, const FElement& Element, const FModelSet::FEntry& Entry,
			const FMaterialSet& Materials)
		{
			FStaticMeshRenderData* Data = Entry.Mesh->GetRenderData();
			for (int32 S = 0; S < Entry.Model.Sections.Num(); ++S)
			{
				const FString* Id =
					Element.MaterialSlots.Find(Entry.Model.Materials[Entry.Model.Sections[S].Material].Name);
				if (Id && Materials.ApplyAt(Component, S, *Id) && Materials.IsGlass(*Id) && Data &&
					Data->LODResources.Num() > 0 && Data->LODResources[0].Sections.IsValidIndex(S))
				{
					Data->LODResources[0].Sections[S].bCastShadow = false;
					Component.MarkRenderStateDirty();
				}
			}
		}

		/** A model file's element: a static mesh component sharing the file's mesh, turned in quarter turns. */
		void PlaceModel(AActor& Actor, const FElement& Element, const FModelSet& Models, FLoadResult& Out)
		{
			UStaticMeshComponent* Component = NewObject<UStaticMeshComponent>(&Actor);
			Attach(Actor, *Component, Element.Translation);
			// Counterclockwise from above in the document; UE's yaw turns the other way.
			Component->SetWorldRotation(FRotator(0, -90.0 * Element.Rotation, 0));
			// The footprints in scene.json are the collision (spec 12.1).
			Component->SetCollisionEnabled(ECollisionEnabled::NoCollision);
			const FModelSet::FEntry& Entry = *Models.Find(Element.Mesh);
			FModelSet::Show(*Component, Entry);
			ApplySlots(*Component, Element, Entry, *Out.Materials);
			Out.Elements.Add(Element.Id, Component);
		}

		class FBufferLoader final : public ISceneLoader
		{
		public:
			virtual bool Load(const FString& PackageDir, AActor& Owner, FLoadResult& Out, FString& Error) override
			{
				FScene Scene;
				if (!ReadScene(PackageDir, Scene, Error))
				{
					return false;
				}
				// Read every mesh first, so a bad package makes no components.
				TArray<FMesh> Meshes;
				Meshes.SetNum(Scene.Elements.Num());
				for (int32 I = 0; I < Scene.Elements.Num(); ++I)
				{
					const FString& Name = Scene.Elements[I].Mesh;
					// A model file is read whole by the model set.
					if (Name.IsEmpty() || Scene.Elements[I].Rotation >= 0)
					{
						continue;
					}
					TArray<uint8> Bytes;
					if (!FFileHelper::LoadFileToArray(Bytes, *(PackageDir / Name)))
					{
						Error = FString::Printf(TEXT("cannot read %s"), *Name);
						return false;
					}
					if (!ReadGlb(Bytes, Meshes[I], Error))
					{
						Error = FString::Printf(TEXT("%s: %s"), *Name, *Error);
						return false;
					}
				}

				if (!FModelSet::Load(PackageDir, Scene, Out.Models, Error))
				{
					return false;
				}
				Out.Materials = FMaterialSet::Load(PackageDir, Scene);
				PlaceFiducials(Owner, Scene, Out);
				for (int32 I = 0; I < Scene.Elements.Num(); ++I)
				{
					const FElement& Element = Scene.Elements[I];
					AActor* Actor = SpawnElementActor(Owner, Element);
					Out.Actors.Add(Element.Id, Actor);
					if (Element.Mesh.IsEmpty())
					{
						continue;
					}
					if (Element.Rotation >= 0)
					{
						PlaceModel(*Actor, Element, *Out.Models, Out);
						continue;
					}
					UProceduralMeshComponent* Component = NewObject<UProceduralMeshComponent>(Actor);
					Attach(*Actor, *Component, Element.Translation);
					Out.Elements.Add(Element.Id, Component);
					if (!FillMesh(*Component, Element, Meshes[I], Out))
					{
						Error = TEXT("the master material is missing from this build");
						return false;
					}
				}
				AddCollision(Owner, Scene, Out.Solids, Out.Actors);
				AddLights(Owner, Scene, Out.Lights, Out.Actors);
				StopFixtureShadows(Scene, Out.Elements);
				ApplyTilts(Scene, Out);
				if (!MakeGlows(Scene, *Out.Models, Out.Elements, Out.Glows))
				{
					Error = TEXT("the emissive material is missing from this build");
					return false;
				}
				Out.ProposedLines = ProposedLines(Scene);
				Out.ProposedLines.Append(Out.Materials->Notes());
				for (const FProposedLine& Line : Out.ProposedLines)
				{
					Out.Proposed.Add(ProposedText(Line));
				}
				Out.Scene = MoveTemp(Scene);
				return true;
			}
		};
	}

	TUniquePtr<ISceneLoader> MakeBufferLoader()
	{
		return MakeUnique<FBufferLoader>();
	}
}
